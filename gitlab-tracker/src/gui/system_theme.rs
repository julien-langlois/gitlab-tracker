//! Whether the desktop is dark or light, for "Same as the system".
//!
//! On Windows and macOS, winit tells egui ([`egui::Context::system_theme`]) and
//! says when it changes. On Linux it doesn't (nothing on X11, only overrides on
//! Wayland), so a thread reads the XDG desktop portal's
//! `org.freedesktop.appearance` `color-scheme` over D-Bus and listens to its
//! changes. A desktop without the portal leaves it unknown: the window then
//! stays dark, and Settings says so.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use bevel_theme::Mode;

// 0: not read yet, or not read on this platform; egui's answer stands.
const DARK: u8 = 1;
const LIGHT: u8 = 2;
/// The portal didn't answer: egui's answer stands (none on Linux).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const UNAVAILABLE: u8 = 3;

/// The desktop's appearance, as last heard.
#[derive(Clone, Debug, Default)]
pub struct SystemAppearance {
    /// What the portal said (Linux): 0 (nothing yet) or one of the constants
    /// above.
    portal: Arc<AtomicU8>,
}

impl SystemAppearance {
    /// Starts listening to the desktop where egui can't (Linux); repaints the
    /// window when the appearance changes.
    pub fn watch(ctx: &egui::Context) -> Self {
        let appearance = Self::default();
        // Tests never talk to the desktop.
        #[cfg(all(target_os = "linux", not(test)))]
        portal::spawn(appearance.portal.clone(), ctx.clone());
        #[cfg(any(not(target_os = "linux"), test))]
        let _ = ctx;
        appearance
    }

    /// The desktop's appearance, `None` while it isn't known.
    pub fn mode(&self, ctx: &egui::Context) -> Option<Mode> {
        match self.portal.load(Ordering::Relaxed) {
            DARK => Some(Mode::Dark),
            LIGHT => Some(Mode::Light),
            _ => ctx.system_theme().map(|theme| match theme {
                egui::Theme::Dark => Mode::Dark,
                egui::Theme::Light => Mode::Light,
            }),
        }
    }
}

/// The appearance a portal `color-scheme` stands for: 1 prefers dark, 2
/// prefers light, 0 (no preference) is the desktop's default look, light.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn mode_of_color_scheme(scheme: u32) -> Option<Mode> {
    match scheme {
        1 => Some(Mode::Dark),
        0 | 2 => Some(Mode::Light),
        _ => None,
    }
}

#[cfg(target_os = "linux")]
mod portal {
    use super::*;
    use futures::StreamExt;
    use zbus::zvariant::{OwnedValue, Value};

    const DESTINATION: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const INTERFACE: &str = "org.freedesktop.portal.Settings";
    const NAMESPACE: &str = "org.freedesktop.appearance";
    const KEY: &str = "color-scheme";

    /// Reads the portal on a thread of its own, then follows its changes.
    #[cfg_attr(test, allow(dead_code))]
    pub(super) fn spawn(state: Arc<AtomicU8>, ctx: egui::Context) {
        let spawned = std::thread::Builder::new()
            .name("system-appearance".into())
            .spawn(move || {
                if let Err(e) = futures::executor::block_on(follow(&state, &ctx)) {
                    tracing::warn!(
                        "desktop appearance: no XDG desktop portal answer ({e}); \
                         \"Same as the system\" stays dark"
                    );
                    state.store(UNAVAILABLE, Ordering::Relaxed);
                    ctx.request_repaint();
                }
            });
        if let Err(e) = spawned {
            tracing::warn!("desktop appearance: thread not started ({e})");
        }
    }

    async fn follow(state: &AtomicU8, ctx: &egui::Context) -> zbus::Result<()> {
        let connection = zbus::Connection::session().await?;
        let proxy = zbus::Proxy::new(&connection, DESTINATION, PATH, INTERFACE).await?;
        // Listening first, so a change between the read and the subscription
        // isn't lost.
        let mut changes = proxy.receive_signal("SettingChanged").await?;
        // `ReadOne` since portal version 2; `Read` (the value wrapped once
        // more) before.
        let value: OwnedValue = match proxy.call("ReadOne", &(NAMESPACE, KEY)).await {
            Ok(value) => value,
            Err(_) => proxy.call("Read", &(NAMESPACE, KEY)).await?,
        };
        store(state, ctx, &value);
        while let Some(message) = changes.next().await {
            let Ok((namespace, key, value)) =
                message.body().deserialize::<(String, String, OwnedValue)>()
            else {
                continue;
            };
            if namespace == NAMESPACE && key == KEY {
                store(state, ctx, &value);
            }
        }
        Ok(())
    }

    fn store(state: &AtomicU8, ctx: &egui::Context, value: &Value<'_>) {
        let mode = color_scheme(value).and_then(mode_of_color_scheme);
        let code = match mode {
            Some(Mode::Dark) => DARK,
            Some(Mode::Light) => LIGHT,
            None => UNAVAILABLE,
        };
        if state.swap(code, Ordering::Relaxed) != code {
            ctx.request_repaint();
        }
    }

    /// The `color-scheme` number in a portal answer, however wrapped.
    pub(super) fn color_scheme(value: &Value<'_>) -> Option<u32> {
        match value {
            Value::U32(n) => Some(*n),
            Value::Value(inner) => color_scheme(inner),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_portal_numbers_read_as_appearances() {
        assert_eq!(mode_of_color_scheme(1), Some(Mode::Dark));
        assert_eq!(mode_of_color_scheme(2), Some(Mode::Light));
        assert_eq!(mode_of_color_scheme(0), Some(Mode::Light));
        assert_eq!(mode_of_color_scheme(7), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_number_is_found_in_a_new_or_an_old_portal_answer() {
        use zbus::zvariant::Value;
        assert_eq!(portal::color_scheme(&Value::U32(1)), Some(1));
        // `Read` wraps the value once more.
        let old = Value::Value(Box::new(Value::U32(2)));
        assert_eq!(portal::color_scheme(&old), Some(2));
        assert_eq!(portal::color_scheme(&Value::from("dark")), None);
    }

    #[test]
    fn without_the_portal_the_appearance_is_egui_s() {
        let ctx = egui::Context::default();
        let appearance = SystemAppearance::watch(&ctx);
        assert_eq!(appearance.mode(&ctx), None);
        appearance.portal.store(LIGHT, Ordering::Relaxed);
        assert_eq!(appearance.mode(&ctx), Some(Mode::Light));
    }
}
