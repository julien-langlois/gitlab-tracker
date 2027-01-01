//! Line icons painted with egui shapes, on a 24×24 grid scaled to the target rect.

use egui::{pos2, Color32, Painter, Pos2, Rect, Shape, Stroke};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    MergeRequests,
    #[cfg(feature = "stats")]
    Stats,
    Settings,
    PanelLeft,
    Columns,
    Help,
    PanelRight,
    Refresh,
    Copy,
    Star,
    StarOutline,
    Sun,
    Moon,
    Minimize,
    Maximize,
    Close,
    Home,
    Plus,
    Search,
    Comment,
    Cockpit,
    Ticket,
    ExternalLink,
    Clipboard,
    ArrowDown,
    ArrowUp,
    Clock,
    /// Three columns of cards: the tracker's board.
    Board,
    /// Lines: the tracker's list.
    List,
    /// The notifications.
    Bell,
    /// Two people: the team page.
    People,
    /// A clock with a back arrow: the journal.
    History,
    /// Stacked layers: the environments.
    Layers,
    /// A heartbeat line: the CI.
    Pulse,
    /// A flag: the milestones.
    Flag,
    /// Two overlapping squares: the overlaps.
    Overlap,
    /// A speedometer: the delivery.
    Gauge,
    /// Cards on top of each other, joined: the stacked MRs.
    Stack,
    /// A shield: the commits' signatures.
    Shield,
    /// A calendar page: a day to come (snooze until Monday).
    Calendar,
    /// An arrow down onto a line: export, save.
    Download,
    /// A price tag: the releases.
    Tag,
    /// Four tiles: every project at a glance.
    Grid,
    /// A snowflake: a deploy freeze.
    Snowflake,
    /// A loop back on itself: the retrospective.
    Retro,
    /// An "i" in a circle: Settings › About.
    Info,
    /// A page with lines and a folded corner: the changelog.
    Document,
    /// A bug: report an issue.
    Bug,
    /// A key: a token to type or replace.
    Key,
    /// A pencil: edit.
    Pencil,
    /// A bin: remove.
    Trash,
    /// A push pin: set by hand (an MR's ticket chosen by hand).
    Pin,
    /// Two chevrons pointing left: collapse the rail.
    ChevronsLeft,
    /// Two chevrons pointing right: expand the rail.
    ChevronsRight,
    /// A chevron: unfold what is under it, or fold it back.
    ChevronDown,
    ChevronUp,
    /// Circles around a dot: what waits on me.
    Target,
    /// An hourglass: what waits on the others.
    Hourglass,
    /// An eye: to review.
    Eye,
    /// One person: assigned to me.
    Person,
    /// A branch joining another: merged.
    Merge,
    /// A cross in a circle: failing.
    CircleCross,
    /// Two arrows apart: open in full.
    Expand,
}

/// Paints `icon` centered in `rect`.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let side = rect.width().min(rect.height());
    let origin = rect.center() - egui::vec2(side, side) / 2.0;
    let scale = side / 24.0;
    let p = |x: f32, y: f32| -> Pos2 { origin + egui::vec2(x, y) * scale };
    let stroke = Stroke::new((1.7 * scale).max(1.0), color);
    let line = |a: Pos2, b: Pos2| {
        painter.line_segment([a, b], stroke);
    };
    let circle = |c: Pos2, r: f32| painter.circle_stroke(c, r * scale, stroke);

    match icon {
        Icon::MergeRequests => {
            circle(p(6.0, 6.0), 2.5);
            circle(p(6.0, 18.0), 2.5);
            circle(p(18.0, 18.0), 2.5);
            line(p(6.0, 8.5), p(6.0, 15.5));
            painter.add(Shape::line(
                vec![p(6.0, 8.5), p(9.0, 12.0), p(15.0, 12.5), p(18.0, 15.5)],
                stroke,
            ));
        }
        #[cfg(feature = "stats")]
        Icon::Stats => {
            line(p(5.0, 20.0), p(5.0, 11.0));
            line(p(11.0, 20.0), p(11.0, 5.0));
            line(p(17.0, 20.0), p(17.0, 13.0));
            line(p(3.0, 20.0), p(21.0, 20.0));
        }
        Icon::Settings => {
            circle(p(12.0, 12.0), 3.0);
            for (a, b) in [
                ((12.0, 2.5), (12.0, 5.5)),
                ((12.0, 18.5), (12.0, 21.5)),
                ((2.5, 12.0), (5.5, 12.0)),
                ((18.5, 12.0), (21.5, 12.0)),
                ((5.3, 5.3), (7.4, 7.4)),
                ((16.6, 16.6), (18.7, 18.7)),
                ((5.3, 18.7), (7.4, 16.6)),
                ((16.6, 7.4), (18.7, 5.3)),
            ] {
                line(p(a.0, a.1), p(b.0, b.1));
            }
        }
        Icon::PanelLeft | Icon::PanelRight => {
            let frame = Rect::from_min_max(p(3.0, 4.0), p(21.0, 20.0));
            painter.rect_stroke(frame, 2.0 * scale, stroke, egui::StrokeKind::Middle);
            let x = if icon == Icon::PanelLeft { 9.0 } else { 15.0 };
            line(p(x, 4.0), p(x, 20.0));
        }
        Icon::Columns => {
            let frame = Rect::from_min_max(p(3.0, 4.0), p(21.0, 20.0));
            painter.rect_stroke(frame, 2.0 * scale, stroke, egui::StrokeKind::Middle);
            line(p(9.0, 4.0), p(9.0, 20.0));
            line(p(15.0, 4.0), p(15.0, 20.0));
        }
        Icon::Help => {
            circle(p(12.0, 12.0), 9.0);
            painter.add(Shape::line(
                vec![
                    p(9.5, 9.5),
                    p(10.5, 7.5),
                    p(13.5, 7.5),
                    p(14.5, 9.5),
                    p(12.0, 12.0),
                    p(12.0, 14.0),
                ],
                stroke,
            ));
            painter.circle_filled(p(12.0, 17.0), 1.1 * scale, color);
        }
        Icon::Refresh => {
            let center = p(12.0, 12.0);
            // Clockwise from the right, around to the top right, where the
            // arc runs into the arrowhead's corner (as Lucide's rotate-cw).
            let mut points: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let t = (i as f32 / 24.0) * 5.55;
                    center + egui::vec2(t.cos(), t.sin()) * 7.5 * scale
                })
                .collect();
            points.push(p(19.5, 8.7));
            painter.add(Shape::line(points, stroke));
            painter.add(Shape::line(
                vec![p(19.5, 4.5), p(19.5, 8.7), p(15.3, 8.7)],
                stroke,
            ));
        }
        Icon::Copy => {
            painter.rect_stroke(
                Rect::from_min_max(p(8.0, 8.0), p(19.0, 20.0)),
                2.0 * scale,
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.add(Shape::line(
                vec![p(5.0, 16.0), p(5.0, 4.0), p(15.0, 4.0)],
                stroke,
            ));
        }
        Icon::Star => {
            // The star is not convex: fill it as a fan of triangles from its center.
            let center = p(12.0, 12.5);
            let points = star(center, 9.0 * scale);
            for i in 0..points.len() {
                let next = points[(i + 1) % points.len()];
                painter.add(Shape::convex_polygon(
                    vec![center, points[i], next],
                    color,
                    Stroke::NONE,
                ));
            }
        }
        Icon::StarOutline => {
            painter.add(Shape::closed_line(star(p(12.0, 12.5), 9.0 * scale), stroke));
        }
        Icon::Sun => {
            circle(p(12.0, 12.0), 4.0);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let (s, c) = a.sin_cos();
                line(
                    p(12.0 + c * 7.0, 12.0 + s * 7.0),
                    p(12.0 + c * 9.5, 12.0 + s * 9.5),
                );
            }
        }
        Icon::Moon => {
            let center = p(12.0, 12.0);
            let points: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let t = 0.9 + (i as f32 / 24.0) * 4.5;
                    center + egui::vec2(t.cos(), t.sin()) * 8.0 * scale
                })
                .collect();
            painter.add(Shape::line(points, stroke));
            painter.add(Shape::line(
                vec![p(17.0, 5.0), p(13.0, 9.0), p(14.0, 14.5), p(19.0, 17.0)],
                stroke,
            ));
        }
        Icon::Minimize => {
            line(p(6.0, 12.0), p(18.0, 12.0));
        }
        Icon::Maximize => {
            painter.rect_stroke(
                Rect::from_min_max(p(6.0, 6.0), p(18.0, 18.0)),
                0.0,
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        Icon::Close => {
            line(p(6.0, 6.0), p(18.0, 18.0));
            line(p(18.0, 6.0), p(6.0, 18.0));
        }
        Icon::Home => {
            painter.add(Shape::closed_line(
                vec![
                    p(3.0, 10.5),
                    p(12.0, 3.0),
                    p(21.0, 10.5),
                    p(21.0, 21.0),
                    p(15.0, 21.0),
                    p(15.0, 15.0),
                    p(9.0, 15.0),
                    p(9.0, 21.0),
                    p(3.0, 21.0),
                ],
                stroke,
            ));
        }
        Icon::Plus => {
            line(p(12.0, 5.0), p(12.0, 19.0));
            line(p(5.0, 12.0), p(19.0, 12.0));
        }
        Icon::Search => {
            circle(p(11.0, 11.0), 6.0);
            line(p(15.5, 15.5), p(20.0, 20.0));
        }
        Icon::Comment => {
            painter.add(Shape::closed_line(
                vec![
                    p(4.0, 5.0),
                    p(20.0, 5.0),
                    p(20.0, 16.0),
                    p(9.0, 16.0),
                    p(4.0, 20.0),
                ],
                stroke,
            ));
        }
        Icon::Cockpit => {
            let center = p(12.0, 18.0);
            let points: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let t = std::f32::consts::PI * (1.0 + i as f32 / 20.0);
                    center + egui::vec2(t.cos(), t.sin()) * 8.0 * scale
                })
                .collect();
            painter.add(Shape::line(points, stroke));
            line(center, p(16.0, 12.0));
        }
        Icon::Ticket => {
            // A ticket stub: notches on both sides, a dashed tear line.
            painter.add(Shape::closed_line(
                vec![
                    p(3.0, 7.0),
                    p(21.0, 7.0),
                    p(21.0, 10.0),
                    p(19.5, 12.0),
                    p(21.0, 14.0),
                    p(21.0, 17.0),
                    p(3.0, 17.0),
                    p(3.0, 14.0),
                    p(4.5, 12.0),
                    p(3.0, 10.0),
                ],
                stroke,
            ));
            for y in [8.5, 11.5, 14.5] {
                line(p(14.0, y), p(14.0, y + 1.5));
            }
        }
        Icon::ExternalLink => {
            painter.add(Shape::line(
                vec![
                    p(18.0, 14.0),
                    p(18.0, 20.0),
                    p(4.0, 20.0),
                    p(4.0, 6.0),
                    p(10.0, 6.0),
                ],
                stroke,
            ));
            painter.add(Shape::line(
                vec![p(14.0, 4.0), p(20.0, 4.0), p(20.0, 10.0)],
                stroke,
            ));
            line(p(20.0, 4.0), p(11.0, 13.0));
        }
        Icon::Clipboard => {
            painter.rect_stroke(
                Rect::from_min_max(p(6.0, 4.0), p(18.0, 21.0)),
                2.0 * scale,
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(9.0, 3.0), p(15.0, 6.0)),
                1.0 * scale,
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        Icon::Bell => {
            painter.add(Shape::line(
                vec![
                    p(6.0, 16.5),
                    p(6.0, 10.5),
                    p(7.0, 7.0),
                    p(9.5, 4.8),
                    p(12.0, 4.2),
                    p(14.5, 4.8),
                    p(17.0, 7.0),
                    p(18.0, 10.5),
                    p(18.0, 16.5),
                ],
                stroke,
            ));
            line(p(4.0, 17.0), p(20.0, 17.0));
            line(p(10.5, 20.0), p(13.5, 20.0));
        }
        Icon::Board => {
            for x in [3.0, 10.0, 17.0] {
                let column = Rect::from_min_max(p(x, 4.0), p(x + 4.5, 20.0));
                painter.rect_stroke(column, 1.5 * scale, stroke, egui::StrokeKind::Middle);
            }
        }
        Icon::List => {
            for y in [6.0, 12.0, 18.0] {
                line(p(4.0, y), p(5.0, y));
                line(p(8.5, y), p(20.0, y));
            }
        }
        Icon::Download => {
            line(p(12.0, 3.5), p(12.0, 15.0));
            painter.add(Shape::line(
                vec![p(7.0, 10.0), p(12.0, 15.0), p(17.0, 10.0)],
                stroke,
            ));
            painter.add(Shape::line(
                vec![p(4.5, 16.0), p(4.5, 20.0), p(19.5, 20.0), p(19.5, 16.0)],
                stroke,
            ));
        }
        Icon::Grid => {
            for (x, y) in [(3.5, 3.5), (13.0, 3.5), (3.5, 13.0), (13.0, 13.0)] {
                painter.add(Shape::closed_line(
                    vec![p(x, y), p(x + 7.5, y), p(x + 7.5, y + 7.5), p(x, y + 7.5)],
                    stroke,
                ));
            }
        }
        Icon::Tag => {
            painter.add(Shape::closed_line(
                vec![
                    p(3.5, 4.5),
                    p(3.5, 11.5),
                    p(12.5, 20.5),
                    p(20.0, 13.0),
                    p(11.0, 4.0),
                    p(4.0, 4.0),
                ],
                stroke,
            ));
            circle(p(8.0, 8.5), 1.6);
        }
        Icon::Snowflake => {
            // Three strokes across, each with a small chevron at both ends.
            for k in 0..3 {
                let a = std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 3.0;
                let (dx, dy) = (a.cos(), a.sin());
                line(
                    p(12.0 - 9.0 * dx, 12.0 - 9.0 * dy),
                    p(12.0 + 9.0 * dx, 12.0 + 9.0 * dy),
                );
                for end in [-1.0f32, 1.0] {
                    let tip = (12.0 + end * 6.0 * dx, 12.0 + end * 6.0 * dy);
                    let (bx, by) = (-dy * 2.6, dx * 2.6);
                    let back = (end * dx * 2.6, end * dy * 2.6);
                    line(p(tip.0, tip.1), p(tip.0 + back.0 + bx, tip.1 + back.1 + by));
                    line(p(tip.0, tip.1), p(tip.0 + back.0 - bx, tip.1 + back.1 - by));
                }
            }
        }
        Icon::Retro => {
            painter.add(Shape::line(
                arc(p(12.0, 12.0), 8.0, 8.0, 40.0, 320.0, scale),
                stroke,
            ));
            painter.add(Shape::line(
                vec![p(18.6, 2.8), p(18.6, 7.2), p(14.4, 7.2)],
                stroke,
            ));
            circle(p(12.0, 12.0), 1.6);
        }
        Icon::Calendar => {
            let page = Rect::from_min_max(p(3.5, 5.0), p(20.5, 20.5));
            painter.rect_stroke(page, 2.5 * scale, stroke, egui::StrokeKind::Middle);
            line(p(3.5, 10.0), p(20.5, 10.0));
            line(p(8.0, 3.0), p(8.0, 7.0));
            line(p(16.0, 3.0), p(16.0, 7.0));
            painter.rect_filled(
                Rect::from_min_max(p(7.0, 13.0), p(10.5, 16.5)),
                0.8 * scale,
                color,
            );
        }
        Icon::Clock => {
            circle(p(12.0, 12.0), 8.5);
            painter.add(Shape::line(
                vec![p(12.0, 7.5), p(12.0, 12.0), p(15.0, 14.0)],
                stroke,
            ));
        }
        Icon::People => {
            circle(p(9.0, 8.0), 3.5);
            painter.add(Shape::line(
                arc(p(9.0, 20.5), 6.5, 6.5, 180.0, 360.0, scale),
                stroke,
            ));
            painter.add(Shape::line(
                vec![
                    p(15.5, 4.8),
                    p(17.6, 5.6),
                    p(18.5, 8.0),
                    p(17.6, 10.4),
                    p(15.5, 11.2),
                ],
                stroke,
            ));
            painter.add(Shape::line(
                vec![p(17.5, 14.5), p(20.0, 16.0), p(21.5, 19.0), p(21.5, 20.5)],
                stroke,
            ));
        }
        Icon::History => {
            painter.add(Shape::line(
                arc(p(12.0, 12.0), 8.5, 8.5, 200.0, 520.0, scale),
                stroke,
            ));
            painter.add(Shape::line(
                vec![p(2.5, 5.5), p(3.6, 9.2), p(7.2, 8.2)],
                stroke,
            ));
            painter.add(Shape::line(
                vec![p(12.0, 7.5), p(12.0, 12.0), p(15.0, 14.0)],
                stroke,
            ));
        }
        Icon::Layers => {
            painter.add(Shape::closed_line(
                vec![p(12.0, 3.5), p(21.0, 8.5), p(12.0, 13.5), p(3.0, 8.5)],
                stroke,
            ));
            painter.add(Shape::line(
                vec![p(3.0, 12.5), p(12.0, 17.5), p(21.0, 12.5)],
                stroke,
            ));
            painter.add(Shape::line(
                vec![p(3.0, 16.5), p(12.0, 21.5), p(21.0, 16.5)],
                stroke,
            ));
        }
        Icon::Pulse => {
            painter.add(Shape::line(
                vec![
                    p(2.5, 12.0),
                    p(7.0, 12.0),
                    p(9.5, 5.0),
                    p(14.0, 19.0),
                    p(16.5, 12.0),
                    p(21.5, 12.0),
                ],
                stroke,
            ));
        }
        Icon::Shield => {
            painter.add(Shape::closed_line(
                vec![
                    p(12.0, 2.5),
                    p(19.5, 5.5),
                    p(19.5, 11.5),
                    p(18.0, 15.5),
                    p(15.0, 18.8),
                    p(12.0, 21.0),
                    p(9.0, 18.8),
                    p(6.0, 15.5),
                    p(4.5, 11.5),
                    p(4.5, 5.5),
                ],
                stroke,
            ));
        }
        Icon::Flag => {
            line(p(5.0, 21.0), p(5.0, 3.5));
            painter.add(Shape::line(
                vec![
                    p(5.0, 4.0),
                    p(18.5, 4.0),
                    p(15.5, 8.5),
                    p(18.5, 13.0),
                    p(5.0, 13.0),
                ],
                stroke,
            ));
        }
        Icon::Overlap => {
            painter.rect_stroke(
                Rect::from_min_max(p(3.5, 3.5), p(14.5, 14.5)),
                2.0 * scale,
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(9.5, 9.5), p(20.5, 20.5)),
                2.0 * scale,
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.rect_filled(
                Rect::from_min_max(p(9.5, 9.5), p(14.5, 14.5)),
                1.0 * scale,
                color.gamma_multiply(0.45),
            );
        }
        Icon::Gauge => {
            // An arc open at the bottom, its needle, its hub.
            let center = p(12.0, 14.0);
            let points: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = std::f32::consts::PI * (0.85 + 1.3 * i as f32 / 24.0);
                    center + egui::vec2(a.cos(), a.sin()) * 8.5 * scale
                })
                .collect();
            painter.add(Shape::line(points, stroke));
            line(center, p(16.5, 8.5));
            painter.circle_filled(center, 1.6 * scale, color);
            line(p(7.0, 20.0), p(17.0, 20.0));
        }
        Icon::Stack => {
            for (top, left) in [(3.5, 3.5), (9.5, 7.5)] {
                painter.rect_stroke(
                    Rect::from_min_max(p(left, top), p(left + 13.0, top + 5.0)),
                    1.5 * scale,
                    stroke,
                    egui::StrokeKind::Middle,
                );
            }
            painter.rect_stroke(
                Rect::from_min_max(p(3.5, 15.5), p(20.5, 20.5)),
                1.5 * scale,
                stroke,
                egui::StrokeKind::Middle,
            );
            line(p(6.0, 8.5), p(6.0, 15.5));
            line(p(10.0, 14.5), p(10.0, 15.5));
        }
        Icon::ArrowDown | Icon::ArrowUp => {
            let (from, to, wing) = if icon == Icon::ArrowDown {
                (5.0, 19.0, 13.0)
            } else {
                (19.0, 5.0, 11.0)
            };
            line(p(12.0, from), p(12.0, to));
            painter.add(Shape::line(
                vec![p(6.0, wing), p(12.0, to), p(18.0, wing)],
                stroke,
            ));
        }
        Icon::Info => {
            circle(p(12.0, 12.0), 9.0);
            line(p(12.0, 11.0), p(12.0, 16.5));
            painter.circle_filled(p(12.0, 7.8), 1.1 * scale, color);
        }
        Icon::Document => {
            painter.add(Shape::closed_line(
                vec![
                    p(14.0, 3.0),
                    p(6.5, 3.0),
                    p(5.0, 4.5),
                    p(5.0, 19.5),
                    p(6.5, 21.0),
                    p(17.5, 21.0),
                    p(19.0, 19.5),
                    p(19.0, 8.0),
                ],
                stroke,
            ));
            painter.add(Shape::line(
                vec![p(14.0, 3.0), p(14.0, 8.0), p(19.0, 8.0)],
                stroke,
            ));
            line(p(9.0, 13.0), p(15.0, 13.0));
            line(p(9.0, 17.0), p(13.0, 17.0));
        }
        Icon::Bug => {
            // The body, rounded at both ends; the head's arc above it.
            painter.rect_stroke(
                Rect::from_min_max(p(7.0, 8.0), p(17.0, 20.5)),
                5.0 * scale,
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.add(Shape::line(
                arc(p(12.0, 8.0), 3.0, 3.0, 180.0, 360.0, scale),
                stroke,
            ));
            line(p(12.0, 11.5), p(12.0, 20.5));
            // Three legs a side.
            line(p(7.0, 13.0), p(3.0, 13.0));
            line(p(17.0, 13.0), p(21.0, 13.0));
            line(p(7.5, 17.5), p(4.0, 19.5));
            line(p(16.5, 17.5), p(20.0, 19.5));
            line(p(8.0, 9.5), p(5.0, 6.5));
            line(p(16.0, 9.5), p(19.0, 6.5));
        }
        Icon::Key => {
            // The bow, then the shaft and its two bits.
            painter.circle_stroke(p(7.5, 16.5), 4.0 * scale, stroke);
            line(p(10.4, 13.6), p(20.0, 4.0));
            line(p(16.5, 7.5), p(19.0, 10.0));
            line(p(14.0, 10.0), p(16.0, 12.0));
        }
        Icon::Pencil => {
            painter.add(Shape::closed_line(
                vec![
                    p(4.0, 20.0),
                    p(4.5, 15.5),
                    p(15.5, 4.5),
                    p(19.5, 8.5),
                    p(8.5, 19.5),
                ],
                stroke,
            ));
            line(p(13.0, 7.0), p(17.0, 11.0));
        }
        Icon::Pin => {
            // Upright: the head, the body flaring out to its base, the needle.
            painter.add(Shape::closed_line(
                vec![
                    p(8.0, 2.5),
                    p(16.0, 2.5),
                    p(16.0, 6.0),
                    p(15.0, 6.0),
                    p(15.0, 11.0),
                    p(19.0, 14.5),
                    p(19.0, 17.0),
                    p(5.0, 17.0),
                    p(5.0, 14.5),
                    p(9.0, 11.0),
                    p(9.0, 6.0),
                    p(8.0, 6.0),
                ],
                stroke,
            ));
            line(p(12.0, 17.0), p(12.0, 22.0));
        }
        Icon::Trash => {
            line(p(4.0, 6.5), p(20.0, 6.5));
            painter.add(Shape::line(
                vec![p(9.0, 6.5), p(9.5, 3.5), p(14.5, 3.5), p(15.0, 6.5)],
                stroke,
            ));
            painter.add(Shape::line(
                vec![p(6.0, 6.5), p(7.0, 20.5), p(17.0, 20.5), p(18.0, 6.5)],
                stroke,
            ));
            line(p(10.0, 10.5), p(10.0, 16.5));
            line(p(14.0, 10.5), p(14.0, 16.5));
        }
        Icon::ChevronDown | Icon::ChevronUp => {
            let (ends, tip) = if icon == Icon::ChevronDown {
                (8.5, 15.5)
            } else {
                (15.5, 8.5)
            };
            painter.add(Shape::line(
                vec![p(5.0, ends), p(12.0, tip), p(19.0, ends)],
                stroke,
            ));
        }
        Icon::Target => {
            circle(p(12.0, 12.0), 9.0);
            circle(p(12.0, 12.0), 5.0);
            painter.circle_filled(p(12.0, 12.0), 1.6 * scale, color);
        }
        Icon::Hourglass => {
            line(p(6.0, 3.0), p(18.0, 3.0));
            line(p(6.0, 21.0), p(18.0, 21.0));
            painter.add(Shape::line(
                vec![
                    p(7.5, 3.0),
                    p(7.5, 7.0),
                    p(12.0, 12.0),
                    p(7.5, 17.0),
                    p(7.5, 21.0),
                ],
                stroke,
            ));
            painter.add(Shape::line(
                vec![
                    p(16.5, 3.0),
                    p(16.5, 7.0),
                    p(12.0, 12.0),
                    p(16.5, 17.0),
                    p(16.5, 21.0),
                ],
                stroke,
            ));
        }
        Icon::Eye => {
            // Two lids meeting at the corners, the iris between them.
            for (y, from, to) in [(17.0, 217.0, 323.0), (7.0, 37.0, 143.0)] {
                painter.add(Shape::line(
                    arc(p(12.0, y), 12.5, 12.5, from, to, scale),
                    stroke,
                ));
            }
            circle(p(12.0, 12.0), 2.8);
        }
        Icon::Person => {
            circle(p(12.0, 8.0), 4.0);
            painter.add(Shape::line(
                arc(p(12.0, 21.0), 7.5, 7.0, 180.0, 360.0, scale),
                stroke,
            ));
        }
        Icon::Merge => {
            circle(p(6.5, 5.5), 2.5);
            circle(p(6.5, 18.5), 2.5);
            circle(p(17.5, 14.0), 2.5);
            line(p(6.5, 8.0), p(6.5, 16.0));
            painter.add(Shape::line(
                vec![p(6.5, 8.0), p(8.5, 11.5), p(11.5, 13.5), p(15.0, 14.0)],
                stroke,
            ));
        }
        Icon::CircleCross => {
            circle(p(12.0, 12.0), 9.0);
            line(p(9.0, 9.0), p(15.0, 15.0));
            line(p(15.0, 9.0), p(9.0, 15.0));
        }
        Icon::Expand => {
            for (corner, wings, tail) in [
                ((20.0, 4.0), [(14.0, 4.0), (20.0, 10.0)], (13.5, 10.5)),
                ((4.0, 20.0), [(10.0, 20.0), (4.0, 14.0)], (10.5, 13.5)),
            ] {
                let corner = p(corner.0, corner.1);
                line(corner, p(tail.0, tail.1));
                painter.add(Shape::line(
                    vec![p(wings[0].0, wings[0].1), corner, p(wings[1].0, wings[1].1)],
                    stroke,
                ));
            }
        }
        Icon::ChevronsLeft | Icon::ChevronsRight => {
            for chevron in chevrons(icon == Icon::ChevronsLeft) {
                painter.add(Shape::line(
                    chevron.iter().map(|&(x, y)| p(x, y)).collect(),
                    stroke,
                ));
            }
        }
    }
}

/// The two chevrons of [`Icon::ChevronsLeft`] / [`Icon::ChevronsRight`], on
/// the 24×24 grid: side by side from x 6 to 18, centred like the other icons.
fn chevrons(left: bool) -> [[(f32, f32); 3]; 2] {
    let (tip, back) = if left { (6.0, 6.0) } else { (18.0, -6.0) };
    [0.0, back].map(|shift| {
        [
            (tip + back + shift, 6.0),
            (tip + shift, 12.0),
            (tip + back + shift, 18.0),
        ]
    })
}

/// Points along an ellipse arc around `center` (radii in grid units), from
/// `from` to `to` degrees (0 = right, clockwise as the y axis points down).
fn arc(center: Pos2, rx: f32, ry: f32, from: f32, to: f32, scale: f32) -> Vec<Pos2> {
    (0..=24)
        .map(|i| {
            let a = (from + (to - from) * i as f32 / 24.0).to_radians();
            pos2(
                center.x + a.cos() * rx * scale,
                center.y + a.sin() * ry * scale,
            )
        })
        .collect()
}

/// The ten corners of a five-pointed star, outer and inner alternating.
fn star(center: Pos2, radius: f32) -> Vec<Pos2> {
    (0..10)
        .map(|i| {
            let r = if i % 2 == 0 { radius } else { radius * 0.45 };
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            pos2(center.x + a.cos() * r, center.y + a.sin() * r)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regression: the rail's expand button drew its chevrons off to the right.
    #[test]
    fn the_chevrons_are_centred_on_the_grid() {
        for left in [true, false] {
            let xs: Vec<f32> = chevrons(left).iter().flatten().map(|&(x, _)| x).collect();
            let min = xs.iter().copied().fold(f32::MAX, f32::min);
            let max = xs.iter().copied().fold(f32::MIN, f32::max);
            assert_eq!((min, max), (6.0, 18.0), "left: {left}");
        }
    }
}
