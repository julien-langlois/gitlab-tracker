//! The window's menus: one surface (raised, outlined, its shadow), a header for
//! what the menu is about, entries with an icon and their key, and choices with
//! a tick on the current one. The entries are the bevel kit's.

use bevel_theme::Theme;
use bevel_widgets::kit::{Menu, MenuHeading, MenuItem};
use egui::{Color32, CornerRadius, Margin, Popup, Response, Ui};

use super::icons::{self, Icon};
use super::tip::split_key;
use super::widgets::hairline;

/// What every menu and panel opened from a button is drawn on.
pub fn surface(ctx: &egui::Context, theme: &Theme) -> egui::Frame {
    egui::Frame::new()
        .fill(theme.palette.raised)
        .stroke(hairline(ctx, theme.palette.border))
        .corner_radius(CornerRadius::same(theme.radii.large))
        .shadow(egui::Shadow {
            offset: [0, 10],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(90),
        })
}

/// Whether a menu named `name` is asked for by the development aid (debug
/// builds): `GITLAB_TRACKER_GUI_MENU=view:4` keeps the fourth view's menu open
/// for a screenshot, `mr:225` that of !225, `display` the table's, and
/// `branch:production` that branch's role.
fn forced(name: &str) -> bool {
    #[cfg(debug_assertions)]
    return std::env::var("GITLAB_TRACKER_GUI_MENU").as_deref() == Ok(name);
    #[cfg(not(debug_assertions))]
    {
        let _ = name;
        false
    }
}

/// The menu a right click on `response` opens, at the pointer, headed by what it
/// is about: `title`, and `detail` under it. `name` is for screenshots.
pub fn context<R>(
    response: &Response,
    width: f32,
    name: &str,
    (title, detail): (&str, &str),
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let mut kept_open = true;
    let mut menu = Menu::context(response)
        .title(title)
        .subtitle(detail)
        .width(width);
    if forced(name) {
        menu = menu.open(&mut kept_open);
    }
    menu.show(add)
}

/// The menu of entries a click on `response` opens under it, `width` wide (the
/// kit's: the arrows go from an entry to the next). `name` is for screenshots.
pub fn dropdown<R>(
    response: &Response,
    width: f32,
    name: &str,
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    if forced(name) {
        Popup::open_id(&response.ctx, Popup::default_response_id(response));
    }
    Menu::new(response).width(width).show(add)
}

/// Whether the menu of `response` is open: what it was opened on stays lit.
pub fn is_open(response: &Response) -> bool {
    Popup::is_id_open(&response.ctx, Popup::default_response_id(response))
}

/// Where the entries go, `width` wide with their margin.
pub fn entries<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.set_width(width);
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::Frame::new()
        .inner_margin(Margin::same(5))
        .show(ui, add)
        .inner
}

/// The name of a group of entries.
pub fn heading(ui: &mut Ui, _theme: &Theme, text: &str) {
    ui.add(MenuHeading::new(text));
}

/// An action: `icon`, and `text` with its key at the right when it ends with
/// one ("Flag (Space)"). A click closes the menu.
pub fn item(ui: &mut Ui, icon: Icon, text: &str) -> Response {
    let (text, key) = keyed(text);
    ui.add(entry(icon, text, key))
}

/// An [`item`] under `key`, which its text does not say.
pub fn item_with_key(ui: &mut Ui, icon: Icon, text: &str, key: Option<&str>) -> Response {
    ui.add(entry(icon, text, key))
}

/// An [`item`] that removes or stops something.
pub fn danger(ui: &mut Ui, icon: Icon, text: &str) -> Response {
    let (text, key) = keyed(text);
    ui.add(entry(icon, text, key).danger())
}

fn keyed(text: &str) -> (&str, Option<&str>) {
    split_key(text).map_or((text, None), |(text, key)| (text, Some(key)))
}

fn entry<'a>(icon: Icon, text: &'a str, key: Option<&'a str>) -> MenuItem<'a> {
    let item = MenuItem::new(text)
        .icon(move |painter, rect, color| icons::paint(painter, rect, icon, color));
    match key {
        Some(key) => item.keycap(key),
        None => item,
    }
}

/// One choice of a group: a tick on the current one, the others in line with it.
pub fn choice(ui: &mut Ui, _theme: &Theme, on: bool, text: &str) -> Response {
    ui.add(MenuItem::new(text).radio(on))
}
