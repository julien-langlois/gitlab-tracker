//! The icon rail: its entries, their badges, captions on a tall window; expanded,
//! each page's name beside its icon.

use super::*;
use bevel_widgets::kit::paint::Crisp as _;

pub(super) fn rail(g: &mut GuiApp, ui: &mut Ui, page: Page) {
    let theme = g.theme;
    let wide = g.rail.expanded;
    let rail_w = rail_width(wide);
    // Expanded, the rows sit closer: their names tell them apart.
    let gap = if wide { 2.0 } else { 6.0 };
    egui::Panel::left("rail")
        .show_separator_line(false)
        .exact_size(rail_w)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(theme.palette.rail)
                .inner_margin(Margin::symmetric(6, 10)),
        )
        .show(ui, |ui| {
            let edge = ui.max_rect().expand2(Vec2::new(6.0, 10.0));
            ui.painter()
                .hairline_v(edge.right() - 0.5, edge.y_range(), theme.palette.border);
            ui.spacing_mut().item_spacing.y = gap;
            let count = |key: &str| g.members.get(key).map_or(0, Vec::len);
            let tones = &theme.tones;
            // The rail's rule: a number only on Today, the one page about what
            // waits on you (your reviews among it). The other pages watch the
            // project: a grey dot, only while what they flag is news (it changed
            // since the page was last open), the count in the tooltip, so the
            // rail stays calm. A red dot is kept for what is broken.
            let today = super::super::today::waiting_count(g);
            let fixed = [
                (Page::Today, today, tones.amber, tl("waiting for you")),
                (Page::Cockpit, count("Blocked"), tones.red, tl("blocked")),
                (
                    Page::Tracker,
                    count("Over estimate"),
                    tones.red,
                    tl("over their estimate"),
                ),
            ];
            // The pages under the rule count what their own page flags.
            let badges: Vec<(Page, usize, bevel_theme::Tone, String)> = fixed
                .iter()
                .filter(|b| b.1 > 0)
                .map(|(page, n, tone, what)| (*page, *n, *tone, format!("{n} {what}")))
                .chain(
                    [
                        Page::Team,
                        Page::Journal,
                        Page::Environments,
                        Page::Ci,
                        Page::Milestones,
                        Page::Overlaps,
                        Page::Releases,
                        Page::Stacks,
                    ]
                    .into_iter()
                    .filter_map(|page| {
                        let b = g.rail_badges.get(page).filter(|b| b.n > 0)?;
                        Some((page, b.n, b.tone, b.hint.clone()))
                    }),
                )
                .collect();
            // The page open marks what it flags as seen.
            let project = g.app.project_id.clone();
            if let Some(b) = badges.iter().find(|b| b.0 == page && b.0 != Page::Today) {
                g.rail_seen.insert((project.clone(), page), b.3.clone());
            }
            ui.vertical_centered(|ui| {
                let mut items = vec![
                    (
                        Page::Today,
                        Icon::Clock,
                        tl("Today"),
                        tl("What waits for you, in every tab"),
                    ),
                    (
                        Page::MergeRequests,
                        Icon::MergeRequests,
                        tl("MRs"),
                        tl("Merge requests"),
                    ),
                    (Page::Cockpit, Icon::Cockpit, tl("Cockpit"), tl("Cockpit")),
                    (
                        Page::Portfolio,
                        Icon::Grid,
                        crate::i18n::tc("rail", "Portfolio"),
                        tl("Portfolio: every open project side by side"),
                    ),
                ];
                if g.app.branches.len() >= 2 {
                    items.push((
                        Page::Promote,
                        Icon::ArrowUp,
                        tl("Promote"),
                        tl("What is ready to go to the next branch"),
                    ));
                }
                if g.app.tracker.is_some() {
                    items.push((
                        Page::Tracker,
                        Icon::Ticket,
                        tl("Tracker"),
                        tl("Linked tickets"),
                    ));
                }
                #[cfg(feature = "stats")]
                items.push((Page::Stats, Icon::Stats, tl("Stats"), tl("Statistics (G)")));
                items.extend([
                    (
                        Page::Team,
                        Icon::People,
                        tl("Team"),
                        tl("Who waits on whom, and who can take the next review"),
                    ),
                    (
                        Page::Availability,
                        Icon::Calendar,
                        crate::i18n::tc("rail", "Away"),
                        tl("Availability: who is away, and what waits on them"),
                    ),
                    (
                        Page::Retro,
                        Icon::Retro,
                        crate::i18n::tc("rail", "Retro"),
                        tl("Retro: how a milestone went, in facts"),
                    ),
                    (
                        Page::Journal,
                        Icon::History,
                        tl("Journal"),
                        tl("What happened, in the order it happened"),
                    ),
                    (
                        Page::Environments,
                        Icon::Layers,
                        tl("Envs"),
                        tl("Environments: what is where, from feature to production"),
                    ),
                    (
                        Page::Ci,
                        Icon::Pulse,
                        tl("CI"),
                        tl("CI / Pipelines: what breaks, what slows down"),
                    ),
                    (
                        Page::Milestones,
                        Icon::Flag,
                        tl("Plan"),
                        tl("Milestones: progress, and whether they make their date"),
                    ),
                    (
                        Page::Overlaps,
                        Icon::Overlap,
                        // A shorter word than the page's title where it is long.
                        crate::i18n::tc("rail", "Overlaps"),
                        tl("Open MRs that change the same files"),
                    ),
                    (
                        Page::Delivery,
                        Icon::Gauge,
                        crate::i18n::tc("rail", "Delivery"),
                        tl("Delivery: DORA, and where the time goes"),
                    ),
                    (
                        Page::Releases,
                        Icon::Tag,
                        crate::i18n::tc("rail", "Releases"),
                        tl("Releases: what shipped, and what the next one will hold"),
                    ),
                    (
                        Page::Stacks,
                        Icon::Stack,
                        crate::i18n::tc("rail", "Stacks"),
                        tl("Stacked MRs: built on each other, and the order to merge them"),
                    ),
                ]);
                // The pages of the persona, and those shown on top of it
                // (Settings › Pages), in the rail's order and grouped by role;
                // the others stay one Ctrl+K away.
                let keys: Vec<&str> = items
                    .iter()
                    .map(|item| super::super::prefs::page_name(item.0))
                    .collect();
                let shown: Vec<(usize, RailEntry)> = g
                    .rail
                    .grouped(&keys)
                    .into_iter()
                    .filter_map(|(group, key)| {
                        let item = items
                            .iter()
                            .find(|item| super::super::prefs::page_name(item.0) == key)?;
                        Some((group, *item))
                    })
                    .collect();
                let rules = shown.windows(2).filter(|w| w[0].0 != w[1].0).count();
                // Expanded, a row per page, names always shown. Narrow: captions
                // (when asked for) while every entry fits with them, else icons
                // alone, smaller still on a short window. Past that the pages
                // scroll between the home and the buttons at the bottom.
                let bottom = 3.0 * (bottom_height(wide) + gap) + 1.0 + gap;
                let room = ui.available_height() - bottom - 16.0;
                // Only the expanded rail names the roles on their bands.
                let names = wide && !g.rail.ungrouped;
                let needed_with = |size: RailSize, gap: f32| {
                    shown.len() as f32 * (size.height() + gap)
                        + rules as f32 * (rule_height(size, names) + gap)
                        + 9.0
                };
                let needed = |size: RailSize| needed_with(size, gap);
                let size = if wide {
                    RailSize::Wide
                } else {
                    [RailSize::Labeled, RailSize::Icon, RailSize::Small]
                        .into_iter()
                        .filter(|size| g.rail.names || *size != RailSize::Labeled)
                        .find(|size| needed(*size) <= room)
                        .unwrap_or(RailSize::Small)
                };
                // Before they scroll, the entries sit closer: none is cut in half.
                let gap = if needed(size) > room { 2.0 } else { gap };
                let scrolls = needed_with(size, gap) > room;
                let entries = |ui: &mut Ui| {
                    let mut previous = None;
                    for (group, (target, icon, label, hint)) in shown {
                        if previous.is_some_and(|before| before != group) {
                            group_rule(ui, &theme, group, size, names, rail_w);
                        }
                        previous = Some(group);
                        let label = match size {
                            RailSize::Labeled => Some(label),
                            RailSize::Wide => Some(items_label(target)),
                            RailSize::Icon | RailSize::Small => None,
                        };
                        let badge = badges
                            .iter()
                            .find(|b| b.0 == target)
                            .map(|b| (b.1, b.2, b.3.clone()));
                        let mut hint = Tip::new().title(items_label(target)).text(hint);
                        if let Some((_, tone, what)) = &badge {
                            hint = hint.dot(tone.fg, what.as_str());
                        }
                        let response = rail_item(
                            ui,
                            &theme,
                            icon,
                            label,
                            items_label(target),
                            size,
                            page == target,
                        );
                        if scrolls && page == target {
                            // The open page brought into view once, when it opens.
                            let id = egui::Id::unique("rail_scrolled_to");
                            if ui.ctx().data(|d| d.get_temp::<Page>(id)) != Some(target) {
                                response.scroll_to_me(Some(Align::Center));
                                ui.ctx().data_mut(|d| d.insert_temp(id, target));
                            }
                        }
                        match badge {
                            Some((n, tone, _)) if target == Page::Today => {
                                rail_badge(ui, &theme, response.rect, n, tone, wide);
                            }
                            Some((_, tone, what))
                                if g.rail_seen.get(&(project.clone(), target)) != Some(&what) =>
                            {
                                let broken = tone == theme.tones.red && can_break(target);
                                rail_dot(ui, &theme, response.rect, broken, wide);
                            }
                            Some(_) => {}
                            None => {}
                        }
                        if response.rich(hint).clicked() {
                            g.open_page(target);
                        }
                    }
                };
                if scrolls {
                    let out = egui::ScrollArea::vertical()
                        .id_salt("rail_pages")
                        .max_height(room.max(0.0))
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.spacing_mut().item_spacing.y = gap;
                                entries(ui);
                            });
                        });
                    let hidden_above = out.state.clamped_offset().y > 0.5;
                    let hidden_below = out.state.clamped_offset().y + out.inner_rect.height()
                        < out.content_size.y - 0.5;
                    scroll_fades(ui, &theme, out.inner_rect, hidden_above, hidden_below);
                } else {
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.y = gap;
                        entries(ui);
                    });
                }
                // From the bottom: the rail's own button, a hairline, then the
                // settings and the shortcuts.
                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    let bottom = if wide { RailSize::Wide } else { RailSize::Icon };
                    let (icon, name, tip) = if wide {
                        (
                            Icon::ChevronsLeft,
                            tl("Collapse the rail"),
                            tl("Collapse the rail (Ctrl+B)"),
                        )
                    } else {
                        (
                            Icon::ChevronsRight,
                            tl("Expand the rail"),
                            tl("Expand the rail (Ctrl+B)"),
                        )
                    };
                    let caption = wide.then(|| tl("Collapse"));
                    if rail_item(ui, &theme, icon, caption, name, bottom, false)
                        .tip(tip)
                        .clicked()
                    {
                        g.toggle_rail();
                    }
                    let (rule, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter()
                        .hairline_h(rule.x_range(), rule.center().y, theme.palette.border);
                    let settings = wide.then(|| tl("Settings"));
                    if rail_item(
                        ui,
                        &theme,
                        Icon::Settings,
                        settings,
                        tl("Settings"),
                        bottom,
                        false,
                    )
                    .tip(tl("Settings (,)"))
                    .clicked()
                    {
                        g.pending.push(Action::OpenSettings);
                    }
                    let shortcuts = wide.then(|| crate::i18n::tc("rail", "Shortcuts"));
                    if rail_item(
                        ui,
                        &theme,
                        Icon::Help,
                        shortcuts,
                        tl("Keyboard shortcuts"),
                        bottom,
                        false,
                    )
                    .tip(tl("Keyboard shortcuts (?)"))
                    .clicked()
                    {
                        g.app.input_mode = InputMode::Help;
                    }
                });
            });
        });
}

/// The height of the buttons under the pages.
fn bottom_height(wide: bool) -> f32 {
    if wide {
        RailSize::Wide.height()
    } else {
        RailSize::Icon.height()
    }
}

/// A count on a rail entry's top-right corner, in `tone` (the kit's
/// [`bevel_widgets::kit::Counter`]), ringed with the rail's colour so it stands
/// off the icon; at the row's end on the expanded rail. A wider number grows it
/// leftwards: its right edge stays inside the rail.
pub(super) fn rail_badge(
    ui: &mut Ui,
    theme: &Theme,
    item: Rect,
    n: usize,
    tone: bevel_theme::Tone,
    wide: bool,
) {
    let ring = ui.painter().add(egui::Shape::Noop);
    let (area, align) = if wide {
        (
            Rect::from_min_max(
                egui::pos2(item.left(), item.top()),
                egui::pos2(item.right() - 8.0, item.bottom()),
            ),
            Align::Center,
        )
    } else {
        (
            Rect::from_min_max(
                egui::pos2(item.left(), item.top() - 2.0),
                egui::pos2(item.right() + 2.0, item.top() + 14.0),
            ),
            Align::Min,
        )
    };
    let mut corner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(area)
            .layout(Layout::right_to_left(align)),
    );
    let count = corner
        .add(bevel_widgets::kit::Counter::new(n as u64).tone(tone))
        .rect;
    ui.painter().set(
        ring,
        egui::epaint::RectShape::filled(
            count.expand(1.5),
            CornerRadius::same((count.height() / 2.0 + 1.5).ceil() as u8),
            theme.palette.rail,
        ),
    );
}

/// The pages whose worst is something broken (a failed deployment, a failed
/// pipeline); the worst of the others is late, or waiting.
fn can_break(page: Page) -> bool {
    matches!(page, Page::Environments | Page::Ci)
}

/// A dot on a rail entry's top-right corner (at the row's end on the expanded
/// rail), red when something is `broken`, else grey: the page has news, its
/// tooltip says what.
pub(super) fn rail_dot(ui: &Ui, theme: &Theme, item: Rect, broken: bool, wide: bool) {
    let center = if wide {
        egui::pos2(item.right() - 14.0, item.center().y)
    } else {
        egui::pos2(item.right() - 3.0, item.top() + 3.0)
    };
    ui.painter().circle_filled(center, 5.5, theme.palette.rail);
    let (radius, color) = if broken {
        (4.0, theme.tones.red.fg)
    } else {
        (3.0, theme.palette.text_secondary)
    };
    ui.painter().circle_filled(center, radius, color);
}

/// A rail entry: its page, icon, caption and what its tooltip says.
type RailEntry = (Page, Icon, &'static str, &'static str);

/// The height of the band between two groups: with the role's name in it on
/// the expanded rail (`names`), a thick rule on the narrow one.
fn rule_height(size: RailSize, names: bool) -> f32 {
    if size == RailSize::Wide && names {
        24.0
    } else {
        3.0
    }
}

/// The band before the pages of `group` (see [`super::super::persona::GROUPS`]),
/// from edge to edge of the rail (`rail_w` wide) so it doesn't read as one more
/// entry: a thick rule on the narrow rail; on the expanded one, the role's name
/// on it when `captioned`, where the pages' names start. Hovered, it names the
/// role.
fn group_rule(
    ui: &mut Ui,
    theme: &Theme,
    group: usize,
    size: RailSize,
    captioned: bool,
    rail_w: f32,
) {
    let p = &theme.palette;
    let persona = super::super::persona::GROUPS
        .get(group)
        .and_then(|(persona, _)| *persona);
    let captioned = captioned && size == RailSize::Wide && persona.is_some();
    let height = rule_height(size, captioned);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    // The caption's band keeps a little air above and below it.
    let band_height = if captioned { height - 4.0 } else { height };
    let band = Rect::from_center_size(rect.center(), Vec2::new(rail_w - 1.0, band_height))
        .translate(Vec2::new(-0.5, 0.0));
    ui.painter().rect_filled(band, CornerRadius::ZERO, p.border);
    let Some(persona) = persona else {
        return;
    };
    if captioned {
        let galley = super::super::board::one_line(
            ui,
            persona.label(),
            fonts::semibold(11.0),
            p.text,
            rail_w - 20.0,
        );
        ui.painter().galley(
            egui::pos2(band.left() + 16.0, band.center().y - galley.size().y / 2.0),
            galley,
            p.text,
        );
    }
    response.rich(
        Tip::new()
            .title(persona.label())
            .text(tl("The pages of this role")),
    );
}

/// Fades over the scrolling pages where more of them hide, above and below.
fn scroll_fades(ui: &Ui, theme: &Theme, area: Rect, above: bool, below: bool) {
    let solid = theme.palette.rail;
    let clear = Color32::from_rgba_unmultiplied(solid.r(), solid.g(), solid.b(), 0);
    let fade = |top: f32, from: Color32, to: Color32| {
        let rect = Rect::from_x_y_ranges(area.x_range(), top..=top + 22.0);
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(rect.left_top(), from);
        mesh.colored_vertex(rect.right_top(), from);
        mesh.colored_vertex(rect.left_bottom(), to);
        mesh.colored_vertex(rect.right_bottom(), to);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 3, 2);
        ui.painter().add(egui::Shape::mesh(mesh));
    };
    if above {
        fade(area.top(), solid, clear);
    }
    if below {
        fade(area.bottom() - 22.0, clear, solid);
    }
}

/// How the rail's entries fit the window's height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RailSize {
    /// An icon over its caption.
    Labeled,
    /// The icon alone.
    Icon,
    /// The icon alone, packed tighter: a short window.
    Small,
    /// The expanded rail: the icon, its page's name beside it.
    Wide,
}

impl RailSize {
    pub(super) fn height(self) -> f32 {
        match self {
            RailSize::Labeled => 46.0,
            RailSize::Icon => 34.0,
            RailSize::Small => 28.0,
            RailSize::Wide => 30.0,
        }
    }
}

/// The name of a page, for the rail's tooltip when its caption is hidden.
pub(super) fn items_label(page: Page) -> &'static str {
    match page {
        Page::Today => tl("Today"),
        Page::MergeRequests | Page::Mr => tl("Merge requests"),
        Page::Cockpit => tl("Cockpit"),
        Page::Promote => tl("Promote"),
        Page::Tracker => tl("Linked tickets"),
        #[cfg(feature = "stats")]
        Page::Stats => tl("Statistics"),
        Page::Team | Page::Person => tl("Team"),
        Page::Journal => tl("Journal"),
        Page::Environments => tl("Environments"),
        Page::Ci => tl("CI / Pipelines"),
        Page::Milestones => tl("Milestones"),
        Page::Overlaps => tl("Overlaps"),
        Page::Delivery => tl("Delivery"),
        Page::Releases => tl("Releases"),
        Page::Stacks => tl("Stacked MRs"),
        Page::Portfolio => tl("Portfolio"),
        Page::Availability => tl("Availability"),
        Page::Retro => tl("Retro"),
    }
}

/// An entry of the icon rail, highlighted when `active`: its icon over a short
/// caption (`label`, when the narrow rail shows them), or beside its page's
/// name on the expanded rail (`size` [`RailSize::Wide`]). `name` is what a
/// screen reader announces, the caption being hidden on a short window.
pub(super) fn rail_item(
    ui: &mut Ui,
    theme: &Theme,
    icon: Icon,
    label: Option<&str>,
    name: &str,
    size: RailSize,
    active: bool,
) -> egui::Response {
    let wide = size == RailSize::Wide;
    let width = if wide { ui.available_width() } else { 40.0 };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, size.height()), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, name)
    });
    let p = &theme.palette;
    let (fill, color) = if active {
        (p.rail_active, p.accent)
    } else {
        let lit = crate::gui::motion::fade(ui.ctx(), response.id, response.hovered());
        (
            p.raised.gamma_multiply(lit),
            p.text_secondary.lerp_to_gamma(p.text, lit),
        )
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    let font = |size: f32| {
        if active {
            fonts::medium(size)
        } else {
            egui::FontId::proportional(size)
        }
    };
    let icon_center = match label {
        _ if wide => egui::pos2(rect.left() + 20.0, rect.center().y),
        Some(_) => egui::pos2(rect.center().x, rect.top() + 16.0),
        None => rect.center(),
    };
    icons::paint(
        ui.painter(),
        Rect::from_center_size(icon_center, Vec2::splat(18.0)),
        icon,
        color,
    );
    match label {
        // Beside the icon, cut short before the row's mark.
        Some(label) if wide => {
            let left = rect.left() + 38.0;
            let room = rect.right() - 24.0 - left;
            let galley = super::super::board::one_line(ui, label, font(13.0), color, room);
            ui.painter().galley(
                egui::pos2(left, rect.center().y - galley.size().y / 2.0),
                galley,
                color,
            );
        }
        Some(label) => {
            // The caption fits the rail: a smaller size for a long word, cut
            // short below 8.5 points.
            let room = RAIL_WIDTH - 6.0;
            let natural = ui
                .painter()
                .layout_no_wrap(label.to_owned(), font(10.0), color)
                .size()
                .x;
            let size = if natural > room {
                (10.0 * room / natural).max(8.5)
            } else {
                10.0
            };
            let galley = super::super::board::one_line(ui, label, font(size), color, room);
            ui.painter().galley(
                egui::pos2(
                    rect.center().x - galley.size().x / 2.0,
                    rect.bottom() - 10.0 - galley.size().y / 2.0,
                ),
                galley,
                color,
            );
        }
        None => {}
    }
    super::super::widgets::focus_ring(ui, theme, &response, 8);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
