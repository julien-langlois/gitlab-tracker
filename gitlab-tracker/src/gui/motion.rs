//! Short transitions: a row lighting up under the pointer, a page coming in.
//! They last egui's `animation_time`, zero with *Reduce motion* on (Settings ›
//! Interface): everything is then in its final state at once.

use egui::{Context, Id, Ui};

/// How long a transition takes, in seconds.
const QUICK: f32 = 0.1;

/// A capture of the window (development aids, debug builds): it would catch
/// things half drawn.
fn captured() -> bool {
    static CAPTURED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        cfg!(debug_assertions)
            && ["SCREENSHOT", "HOVER"]
                .iter()
                .any(|name| std::env::var_os(format!("GITLAB_TRACKER_GUI_{name}")).is_some())
    });
    *CAPTURED
}

/// Sets how long the window's transitions take; each frame, as applying a theme
/// sets the style again.
pub fn set(ctx: &Context, reduced: bool) {
    let time = if reduced || captured() { 0.0 } else { QUICK };
    if ctx.global_style().animation_time != time {
        ctx.global_style_mut(|style| style.animation_time = time);
    }
}

/// Whether nothing moves: what pulses stays still too.
pub fn reduced(ctx: &Context) -> bool {
    ctx.global_style().animation_time <= 0.0
}

/// How far `on` is, 0 to 1, for the widget `id`.
pub fn fade(ctx: &Context, id: Id, on: bool) -> f32 {
    ctx.animate_bool(id.with("fade"), on)
}

/// The opacity of the page `key` in `ui`: it comes in when another one was
/// shown before.
pub fn page_in(ui: &Ui, key: impl std::hash::Hash + std::fmt::Debug) -> f32 {
    /// The opacity a page starts from: no flash of an empty window.
    const FROM: f32 = 0.4;
    let ctx = ui.ctx();
    let id = Id::unique("page_in");
    let key = Id::unique(key);
    let now = ui.input(|i| i.time);
    let (shown, since) = ctx
        .data(|d| d.get_temp::<(Id, f64)>(id))
        .unwrap_or((key, f64::NEG_INFINITY));
    let since = if shown == key { since } else { now };
    ctx.data_mut(|d| d.insert_temp(id, (key, since)));
    let time = f64::from(ctx.global_style().animation_time) * 1.5;
    if time <= 0.0 || now - since >= time {
        return 1.0;
    }
    ctx.request_repaint();
    FROM + (1.0 - FROM) * ((now - since) / time) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_comes_in_and_is_there_at_once_with_reduced_motion() {
        for (reduced, first) in [(false, 0.4), (true, 1.0)] {
            let ctx = Context::default();
            set(&ctx, reduced);
            let mut seen = Vec::new();
            for (time, page) in [(0.0, "a"), (1.0, "b"), (2.0, "b")] {
                let input = egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| seen.push(page_in(ui, page)));
                output.textures_delta.clear();
            }
            assert_eq!(seen, [1.0, first, 1.0], "reduced: {reduced}");
        }
    }
}
