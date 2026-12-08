//! The first launch's third step, once the persona is picked: how should the
//! project's merge requests come in? Automatically as they are opened, by hand,
//! or every open one now (and the new ones after). Settings › Sync changes it
//! later.

use super::*;
use crate::gui::persona::choice_card_base;
use crate::gui::widgets::{focus_ring, switch};
use crate::i18n::tn;
use bevel_theme::fonts;
use bevel_widgets::kit::paint::Crisp as _;
use egui::{Color32, Painter, Pos2, Rect, Sense, Stroke};

/// Past this many open MRs, the first read is said to take a while.
const MANY_OPEN_MRS: usize = 150;

/// How the project's MRs come in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intake {
    /// The new ones are tracked as they are opened (`discover_new_mrs`).
    Automatic,
    /// Only what is typed in the search field.
    ByHand,
    /// Every MR open now, read as the window opens.
    EveryOpen,
}

impl Intake {
    const ALL: [Intake; 3] = [Intake::Automatic, Intake::ByHand, Intake::EveryOpen];

    fn label(self) -> &'static str {
        tl(match self {
            Intake::Automatic => "Automatic",
            Intake::ByHand => "By hand",
            Intake::EveryOpen => "Everything open",
        })
    }

    fn icon(self) -> Icon {
        match self {
            Intake::Automatic => Icon::Refresh,
            Intake::ByHand => Icon::Search,
            Intake::EveryOpen => Icon::MergeRequests,
        }
    }

    fn blurb(self, open: OpenCount) -> String {
        match (self, open) {
            (Intake::Automatic, _) => tl("Every MR opened on GitLab from now on is tracked on its own. The ones already open stay out until you add them.").to_string(),
            (Intake::ByHand, _) => tl("Nothing is added for you. Type an MR number in the search field, or @ and a milestone to track all of its MRs.").to_string(),
            (Intake::EveryOpen, OpenCount::Known(n)) => tn(
                n as u64,
                "{n} MR open today is tracked as the window opens. A clean start for a team board.",
                "{n} MRs open today are tracked as the window opens. A clean start for a team board.",
            ),
            (Intake::EveryOpen, _) => tl("Every MR open today is tracked as the window opens. A clean start for a team board.").to_string(),
        }
    }
}

/// How many MRs are open on the project, read in the background.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenCount {
    Reading,
    Known(usize),
    /// No token at hand, or GitLab did not answer: the step does without.
    Unknown,
}

/// The step's choice, and the count it shows.
pub struct SyncStep {
    pub intake: Intake,
    /// With "Everything open": the new ones are tracked too afterwards.
    pub keep_new: bool,
    pub open: OpenCount,
    rx: Option<Receiver<Option<usize>>>,
}

impl Default for SyncStep {
    fn default() -> Self {
        Self {
            intake: Intake::Automatic,
            keep_new: true,
            open: OpenCount::Unknown,
            rx: None,
        }
    }
}

impl SyncStep {
    /// Starts counting the open MRs of `entry` with its saved token. Blocks
    /// nothing: the keyring and GitLab are read on the runtime.
    pub fn count_open_mrs(&mut self, ctx: &egui::Context, entry: &ProjectEntry) {
        let (done, rx) = std::sync::mpsc::channel();
        let url = entry.gitlab_url.clone();
        let project_id = entry.project_id.clone();
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let key = url.clone();
            let token =
                tokio::task::spawn_blocking(move || crate::storage::stored_gitlab_token(&key))
                    .await
                    .ok()
                    .flatten();
            let count = match token {
                Some(token) => {
                    let fetch = crate::gitlab::FetchContext {
                        base_url: url,
                        token: Arc::new(token),
                        project_id,
                        branches: Vec::new(),
                    };
                    crate::gitlab::fetch_open_mr_ids(&fetch)
                        .await
                        .map(|ids| ids.len())
                }
                None => None,
            };
            let _ = done.send(count);
            ctx.request_repaint();
        });
        self.open = OpenCount::Reading;
        self.rx = Some(rx);
    }

    /// Takes the count once it came.
    fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        if let Ok(count) = rx.try_recv() {
            if count.is_none() {
                tracing::warn!("The open MRs could not be counted for the first run");
            }
            self.open = count.map_or(OpenCount::Unknown, OpenCount::Known);
            self.rx = None;
        }
    }

    /// Whether the new MRs are tracked as they are opened.
    pub fn discover_new_mrs(&self) -> bool {
        match self.intake {
            Intake::Automatic => true,
            Intake::ByHand => false,
            Intake::EveryOpen => self.keep_new,
        }
    }
}

/// The step on the whole window: its title, the cards, what the choice does,
/// then its footer.
pub fn sync_step(ui: &mut Ui, theme: &Theme, step: &mut SyncStep, project: &str) -> StepOutcome {
    step.poll();
    let mut outcome = StepOutcome::Stay;
    egui::Panel::bottom("sync_footer")
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(theme.palette.raised))
        .show(ui, |ui| {
            super::super::dialogs::footer(ui, theme, |ui| {
                ui.label(muted(
                    theme,
                    tl("For this project. Each project has its own."),
                ));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if button(ui, theme, None, tl("Open the window"), true).clicked() {
                        outcome = StepOutcome::Open;
                    }
                    if button(ui, theme, None, tl("Back"), false).clicked() {
                        outcome = StepOutcome::Back;
                    }
                });
            });
        });
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(theme.palette.raised)
                .inner_margin(Margin {
                    left: 28,
                    right: 28,
                    top: 24,
                    bottom: 16,
                }),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(
                semibold(tl("Step 3 of 3 · Your merge requests").to_uppercase(), theme.text_size - 3.0)
                    .color(theme.palette.text_muted),
            );
            ui.label(semibold(tl("How should merge requests come in?"), theme.text_size + 7.0));
            ui.label(
                RichText::new(tf(
                    "For {project}. Only what you track is refreshed, notified and counted. You can change this any time in Settings › Sync.",
                    &[("project", project)],
                ))
                .size(theme.text_size - 0.5)
                .color(theme.palette.text_secondary),
            );
            ui.add_space(14.0);
            let gap = 10.0;
            let width = ((ui.available_width() - gap * 2.0) / 3.0).floor();
            let height = Intake::ALL
                .iter()
                .map(|i| card_height(ui, theme, *i, step.open, width))
                .fold(0.0, f32::max);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for intake in Intake::ALL {
                    let on = step.intake == intake;
                    if intake_card(ui, theme, intake, step.open, on, Vec2::new(width, height)).clicked() {
                        step.intake = intake;
                    }
                }
            });
            ui.add_space(12.0);
            summary(ui, theme, step);
        });
    outcome
}

/// Height of the drawing that shows how MRs flow in.
const FLOW_HEIGHT: f32 = 66.0;

fn card_height(ui: &Ui, theme: &Theme, intake: Intake, open: OpenCount, width: f32) -> f32 {
    let blurb = ui.painter().layout(
        intake.blurb(open),
        egui::FontId::proportional(theme.text_size - 1.5),
        Color32::WHITE,
        width - 32.0,
    );
    16.0 + 32.0 + 12.0 + FLOW_HEIGHT + 10.0 + blurb.size().y + 16.0
}

/// A way in: its icon and name (with "Recommended" on the automatic one), the
/// drawing of its flow, what it does.
fn intake_card(
    ui: &mut Ui,
    theme: &Theme,
    intake: Intake,
    open: OpenCount,
    on: bool,
    size: Vec2,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, intake.label())
    });
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let p = &theme.palette;
    let inner = choice_card_base(ui, theme, rect, &response, on, intake.icon());
    let painter = ui.painter();
    let name = painter.layout_no_wrap(
        intake.label().to_string(),
        fonts::semibold(theme.text_size),
        p.text,
    );
    let name_pos = Pos2::new(
        inner.left() + 44.0,
        inner.top() + 16.0 - name.size().y / 2.0,
    );
    let name_right = name_pos.x + name.size().x;
    painter.galley(name_pos, name, p.text);
    if intake == Intake::Automatic {
        let badge = painter.layout_no_wrap(
            tl("Recommended").to_string(),
            fonts::semibold(theme.text_size - 3.0),
            theme.tones.blue.fg,
        );
        let pill = Rect::from_min_size(
            Pos2::new(
                name_right + 8.0,
                inner.top() + 16.0 - badge.size().y / 2.0 - 2.0,
            ),
            badge.size() + Vec2::new(14.0, 4.0),
        );
        painter.crisp_frame(
            pill,
            CornerRadius::same(9),
            theme.tones.blue.bg,
            theme.tones.blue.fg.gamma_multiply(0.5),
        );
        painter.galley(pill.min + Vec2::new(7.0, 2.0), badge, theme.tones.blue.fg);
    }
    let flow = Rect::from_min_size(
        Pos2::new(inner.left(), inner.top() + 44.0),
        Vec2::new(inner.width(), FLOW_HEIGHT),
    );
    paint_flow(painter, theme, flow, intake, open);
    let blurb = painter.layout(
        intake.blurb(open),
        egui::FontId::proportional(theme.text_size - 1.5),
        p.text_secondary,
        inner.width(),
    );
    painter.galley(
        Pos2::new(inner.left(), flow.bottom() + 10.0),
        blurb,
        p.text_secondary,
    );
    focus_ring(ui, theme, &response, theme.radii.large);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The little drawing of a way in: GitLab on the left, the tracker on the
/// right, and what goes between them.
fn paint_flow(painter: &Painter, theme: &Theme, rect: Rect, intake: Intake, open: OpenCount) {
    let p = &theme.palette;
    let radius = CornerRadius::same(theme.radii.medium);
    painter.crisp_frame(rect, radius, p.input, p.border_soft);
    let small = egui::FontId::proportional(theme.text_size - 4.0);
    let box_size = Vec2::new(52.0, 30.0);
    let mid = rect.center().y;
    let gitlab = Rect::from_center_size(
        Pos2::new(rect.left() + 12.0 + box_size.x / 2.0, mid),
        box_size,
    );
    let tracker = Rect::from_center_size(
        Pos2::new(rect.right() - 12.0 - box_size.x / 2.0, mid),
        box_size,
    );
    painter.crisp_frame(gitlab, radius, p.raised, p.border);
    painter.text(
        gitlab.center(),
        egui::Align2::CENTER_CENTER,
        "GitLab",
        small.clone(),
        p.text_muted,
    );
    painter.crisp_frame(
        tracker,
        radius,
        theme.tones.blue.bg,
        theme.tones.blue.fg.gamma_multiply(0.45),
    );
    painter.text(
        tracker.center(),
        egui::Align2::CENTER_CENTER,
        crate::i18n::tc("flow", "Tracker"),
        small.clone(),
        theme.tones.blue.fg,
    );
    let (left, right) = (gitlab.right() + 8.0, tracker.left() - 8.0);
    let span = right - left;
    match intake {
        Intake::Automatic => {
            // Dotted path; "now" splits the MRs left out from those coming in.
            let mut x = left;
            while x < right {
                painter.circle_filled(Pos2::new(x, mid), 0.8, p.border);
                x += 5.0;
            }
            let now = left + span * 0.34;
            painter.hairline_v(
                now,
                egui::Rangef::new(rect.top() + 8.0, rect.bottom() - 18.0),
                theme.tones.amber.fg,
            );
            painter.text(
                Pos2::new(now, rect.bottom() - 9.0),
                egui::Align2::CENTER_CENTER,
                crate::i18n::tc("flow", "now"),
                small.clone(),
                theme.tones.amber.fg,
            );
            for k in 0..2 {
                painter.circle_filled(
                    Pos2::new(left + 8.0 + k as f32 * 12.0, mid),
                    3.5,
                    p.text_muted.gamma_multiply(0.6),
                );
            }
            for k in 0..3 {
                let x = now + 14.0 + k as f32 * (right - now - 24.0) / 2.0;
                painter.circle_filled(Pos2::new(x, mid), 3.5, theme.tones.green.fg);
            }
        }
        Intake::ByHand => {
            let field = Rect::from_center_size(
                Pos2::new(left + span / 2.0, mid),
                Vec2::new(span.min(130.0), 24.0),
            );
            painter.crisp_frame(field, CornerRadius::same(4), p.input, p.accent);
            let mono = egui::FontId::monospace(theme.text_size - 2.0);
            let typed = painter.layout_no_wrap("!42".to_string(), mono, p.text);
            let at = Pos2::new(field.left() + 9.0, mid - typed.size().y / 2.0);
            let caret = at.x + typed.size().x + 2.0;
            painter.galley(at, typed, p.text);
            painter.vline(caret, (mid - 6.0)..=(mid + 6.0), Stroke::new(1.2, p.text));
            painter.text(
                Pos2::new(field.right() - 9.0, mid),
                egui::Align2::RIGHT_CENTER,
                crate::i18n::tc("key", "Enter"),
                small,
                p.text_muted,
            );
        }
        Intake::EveryOpen => {
            // A stack of MR rows, the count beside, an arrow to the tracker.
            for k in 0..4 {
                let row = Rect::from_min_size(
                    Pos2::new(
                        left + 2.0 + k as f32 * 4.0,
                        rect.top() + 10.0 + k as f32 * 9.0,
                    ),
                    Vec2::new((span * 0.42).min(64.0), 10.0),
                );
                let fill = if k == 3 {
                    theme.tones.blue.bg
                } else {
                    p.raised
                };
                painter.crisp_frame(row, CornerRadius::same(2), fill, p.border);
            }
            let label = match open {
                OpenCount::Known(n) => tn(n as u64, "{n} open", "{n} open"),
                OpenCount::Reading => "…".to_string(),
                OpenCount::Unknown => tl("all open").to_string(),
            };
            let from = left + (span * 0.42).min(64.0) + 18.0;
            painter.text(
                Pos2::new(from, mid - 7.0),
                egui::Align2::LEFT_CENTER,
                label,
                fonts::semibold(theme.text_size - 3.0),
                theme.tones.blue.fg,
            );
            let y = mid + 8.0;
            painter.hairline_h(egui::Rangef::new(from, right - 4.0), y, p.accent);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(right, y),
                    Pos2::new(right - 6.0, y - 3.5),
                    Pos2::new(right - 6.0, y + 3.5),
                ],
                p.accent,
                Stroke::NONE,
            ));
        }
    }
}

/// Under the cards: what the choice does when the window opens, in three facts.
fn summary(ui: &mut Ui, theme: &Theme, step: &mut SyncStep) {
    let p = &theme.palette;
    let count = |n: OpenCount| match n {
        OpenCount::Known(n) => Some(n),
        _ => None,
    };
    let open = count(step.open);
    let (title, facts): (&str, [(&str, String); 3]) = match step.intake {
        Intake::Automatic => (
            tl("From now on"),
            [
                (
                    tl("New MRs"),
                    tl("Added as they are opened, within a sentinel check").to_string(),
                ),
                (
                    tl("Already open"),
                    match open {
                        Some(n) => tn(
                            n as u64,
                            "{n} stays out: add it any time",
                            "{n} stay out: add them any time",
                        ),
                        None => tl("They stay out: add them any time").to_string(),
                    },
                ),
                (
                    tl("GitLab calls"),
                    tl("One light list when something new shows up").to_string(),
                ),
            ],
        ),
        Intake::ByHand => (
            tl("Only what you choose"),
            [
                (
                    tl("Add one"),
                    tl("!42 then Enter in the search field").to_string(),
                ),
                (
                    tl("A milestone"),
                    tl("@ and its name tracks all of its MRs").to_string(),
                ),
                (
                    tl("GitLab calls"),
                    tl("None until you add a first MR").to_string(),
                ),
            ],
        ),
        Intake::EveryOpen => (
            tl("A full board from the start"),
            [
                (
                    tl("First read"),
                    match open {
                        Some(n) => tn(n as u64, "{n} MR", "{n} MRs"),
                        None => tl("Every open MR").to_string(),
                    },
                ),
                (
                    tl("Then"),
                    if step.keep_new {
                        tl("New MRs added as they are opened")
                    } else {
                        tl("Only what you add")
                    }
                    .to_string(),
                ),
                (
                    tl("Token"),
                    tl("Same rights as now, nothing more").to_string(),
                ),
            ],
        ),
    };
    egui::Frame::new()
        .fill(p.panel)
        .stroke(crate::gui::widgets::hairline(ui.ctx(), p.border_soft))
        .corner_radius(CornerRadius::same(theme.radii.large))
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal(|ui| {
                ui.label(semibold(title, theme.text_size - 0.5));
                if step.open == OpenCount::Reading {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(muted(theme, tl("Counting the open MRs…")));
                        spinner(ui, 12.0, theme.palette.accent);
                    });
                }
            });
            let gap = 12.0;
            let width = ((ui.available_width() - gap * 2.0) / 3.0).floor();
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (key, value) in &facts {
                    ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(width);
                        let top = ui.cursor().top();
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let left = ui.cursor().left();
                        egui::Frame::new()
                            .inner_margin(Margin { left: 10, ..Margin::ZERO })
                            .show(ui, |ui| {
                                ui.label(muted(theme, *key).size(theme.text_size - 2.0));
                                ui.add(egui::Label::new(RichText::new(value).size(theme.text_size - 1.0).color(p.text)).wrap());
                            });
                        let bottom = ui.min_rect().bottom();
                        ui.painter().hairline_v(left, egui::Rangef::new(top, bottom), p.border);
                    });
                }
            });
            if step.intake == Intake::EveryOpen {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if switch(ui, theme, step.keep_new, tl("Keep adding new ones as they are opened")).clicked() {
                        step.keep_new = !step.keep_new;
                    }
                });
                if let Some(n) = open.filter(|n| *n > MANY_OPEN_MRS) {
                    ui.label(
                        RichText::new(tn(
                            n as u64,
                            "{n} MR: the first read takes a few minutes; the window is usable meanwhile.",
                            "{n} MRs: the first read takes a few minutes; the window is usable meanwhile.",
                        ))
                        .size(theme.text_size - 1.5)
                        .color(theme.tones.amber.fg),
                    );
                }
            }
        });
}
