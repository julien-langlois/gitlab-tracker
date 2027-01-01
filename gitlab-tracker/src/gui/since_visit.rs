//! "Since your last visit": what is new on an MR since it was last opened, on
//! its page and as a dot in the table.

use bevel_theme::{Theme, Tone};
use egui::{CornerRadius, Margin, Rect, Sense, Ui, Vec2};

use super::icons::{self, Icon};
use super::tip::{Stat, Tip, TipExt};
use super::widgets::{close_button, muted, text_link};
use super::{tones, GuiApp, Page};
use crate::app::{News, Visit};
use crate::i18n::{tf, tl, tn};
use crate::models::TrackedMr;

/// The MR whose page is open, and when it was opened before: what is new since
/// then stays said while the page is.
pub struct Visiting {
    mr: String,
    before: Option<Visit>,
}

/// Follows the MR page: opening it is a visit, and so is leaving it, as what
/// came meanwhile was in view.
pub fn follow(g: &mut GuiApp) {
    let shown = (g.page() == Page::Mr)
        .then(|| g.app.selected_mr())
        .flatten()
        // Not read yet: a visit would see nothing.
        .filter(|mr| !mr.web_url.is_empty())
        .map(|mr| mr.id.clone());
    if g.visiting.as_ref().map(|v| &v.mr) == shown.as_ref() {
        return;
    }
    leave(g);
    if let Some(mr) = shown {
        let before = g.app.visits.get(&mr).cloned();
        crate::actions::visit(&mut g.app, &mr, false);
        g.visiting = Some(Visiting { mr, before });
    }
}

/// The MR page closes, or its tab is left: back on it, what was new is seen.
pub fn leave(g: &mut GuiApp) {
    if let Some(left) = g.visiting.take() {
        crate::actions::visit(&mut g.app, &left.mr, false);
    }
}

/// As [`leave`], waiting for the database: the window closes.
pub fn leave_at_exit(g: &mut GuiApp) {
    let Some(left) = g.visiting.take() else {
        return;
    };
    let visit = g.app.visit(&left.mr, false).filter(|_| !g.app.read_only);
    if let Some(visit) = visit {
        let (url, project) = (&g.app.base_url, &g.app.project_id);
        super::block_on(crate::storage::save_visit_async(
            url, project, &left.mr, &visit,
        ));
    }
}

/// One thing new: what it says, its tone when it matters, and the section of
/// the MR's page that shows it.
type Line = (String, Option<Tone>, &'static str);

fn lines(news: &News, theme: &Theme) -> Vec<Line> {
    let count = |n: usize, text: String, section| (n > 0).then_some((text, None, section));
    let of = |n: usize, one, many| tn(n as u64, one, many);
    let mut lines: Vec<Line> = Vec::new();
    if news.merged {
        lines.push((tl("Merged").into(), Some(theme.tones.purple), "timeline"));
    }
    lines.extend(news.commits.map(|n| {
        let text = match n {
            0 => tl("branch rewritten").to_string(),
            n => of(n, "{n} new commit", "{n} new commits"),
        };
        (text, None, "commits")
    }));
    let (threads, replies) = (news.threads, news.replies);
    lines.extend(count(
        threads,
        of(threads, "{n} new thread", "{n} new threads"),
        "discussions",
    ));
    lines.extend(count(
        replies,
        of(replies, "a reply in {n} thread", "replies in {n} threads"),
        "discussions",
    ));
    lines.extend(count(
        news.approvals,
        of(news.approvals, "{n} approval", "{n} approvals"),
        "timeline",
    ));
    lines.extend(news.pipeline.map(|state| {
        let (label, tone) = tones::pipeline(state, &theme.tones);
        let text = format!("{} · {label}", tl("CI"));
        (text, Some(tone), "pipelines")
    }));
    lines
}

/// The line of the MR's page: each thing new a link to where it is; the section
/// asked for, when one is clicked.
pub fn banner(g: &mut GuiApp, ui: &mut Ui, mr: &TrackedMr) -> Option<&'static str> {
    let theme = g.theme;
    let before = g
        .visiting
        .as_ref()
        .filter(|v| v.mr == mr.id)?
        .before
        .as_ref()?;
    let news = News::of(mr, before, g.app.config.gitlab_username.as_deref())?;
    let when = crate::utils::format_relative_date(&before.at);
    let mut asked = None;
    let mut seen = false;
    egui::Frame::new()
        .fill(theme.tones.blue.bg.gamma_multiply(0.6))
        .corner_radius(CornerRadius::same(theme.radii.medium))
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let close = 24.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                icons::paint(ui.painter(), rect, Icon::Eye, theme.tones.blue.fg);
                let width = ui.available_width() - close - 8.0;
                ui.allocate_ui(Vec2::new(width, ui.spacing().interact_size.y), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.set_width(width);
                        ui.label(tf("Since your last visit, {when}:", &[("when", &when)]));
                        for (i, (text, tone, section)) in lines(&news, &theme).iter().enumerate() {
                            if i > 0 {
                                ui.label(muted(&theme, "·"));
                            }
                            if let Some(tone) = tone {
                                super::widgets::dot(ui, tone.fg, 6.0);
                            }
                            if text_link(ui, text).clicked() {
                                asked = Some(*section);
                            }
                        }
                    });
                });
                seen = close_button(ui, tl("Mark as seen"))
                    .tip(tl("Mark as seen"))
                    .clicked();
            });
        });
    ui.add_space(12.0);
    if seen {
        crate::actions::visit(&mut g.app, &mr.id, false);
        if let Some(visiting) = &mut g.visiting {
            visiting.before = g.app.visits.get(&mr.id).cloned();
        }
    }
    asked
}

/// What the dot of the table's row says.
pub fn tip(mr: &TrackedMr, news: &News, theme: &Theme) -> Tip {
    lines(news, theme).into_iter().fold(
        Tip::new()
            .mr(&mr.id, &mr.title)
            .note(tl("Since your last visit")),
        |tip, (text, tone, _)| tip.dot(tone.map_or(theme.palette.accent, |t| t.fg), text),
    )
}

/// The dot before the number of an MR with something new, on hover what.
pub fn mark(ui: &mut Ui, theme: &Theme, center: egui::Pos2, tip: Tip) {
    let rect = Rect::from_center_size(center, Vec2::new(10.0, 20.0));
    ui.painter()
        .circle_filled(center, 3.0, theme.palette.accent);
    let response = ui.interact(rect, ui.scope_id().with("news"), Sense::hover());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Image, true, tl("New since your last visit"))
    });
    response.rich(tip);
}

/// What is new, as figures for the MR's hover card.
pub fn facts(news: &News, theme: &Theme) -> Option<Stat> {
    let n = lines(news, theme).len();
    (n > 0).then(|| {
        let first = lines(news, theme).swap_remove(0).0;
        let text = match n {
            1 => first,
            n => format!("{first} +{}", n - 1),
        };
        Stat::new(tl("Since your last visit"), text).color(theme.palette.accent)
    })
}
