use gpui::{
    Context, FontWeight, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled as _, div, px,
};
use rust_i18n::t;

use crate::device_art::render_brand_row;
use crate::panels_header::{render_active_sessions, render_sidebar_footer};
use crate::primitives::{icon_button, icon_svg, nav_item};
use crate::theme::{ThemeColors, theme};
use crate::workspace_view::{ActiveSection, WorkspaceView};

const NAV_ITEMS: [(&str, &str, &str, ActiveSection); 7] = [
    (
        "nav-devices",
        "icons/monitor.svg",
        "sidebar.all_devices",
        ActiveSection::Connect,
    ),
    (
        "nav-fav",
        "icons/star.svg",
        "sidebar.favorites",
        ActiveSection::Favorites,
    ),
    (
        "nav-recent",
        "icons/clock.svg",
        "sidebar.recent",
        ActiveSection::AddressBook,
    ),
    (
        "nav-files",
        "icons/folder.svg",
        "sidebar.shared_files",
        ActiveSection::SharedFiles,
    ),
    (
        "nav-team",
        "icons/users.svg",
        "sidebar.team_lan",
        ActiveSection::Lan,
    ),
    (
        "nav-sec",
        "icons/shield.svg",
        "sidebar.security",
        ActiveSection::Security,
    ),
    (
        "nav-prefs",
        "icons/settings.svg",
        "sidebar.preferences",
        ActiveSection::Settings,
    ),
];

/// Renders `AirDesk`'s frosted left sidebar with My Device card, nav items, and `AirDrop` box.
pub fn render_sidebar(
    device_name: &str,
    own_peer_id: &str,
    host_pin: Option<&str>,
    section: ActiveSection,
    sessions: &[(usize, String, bool)],
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement + use<> {
    let colors = theme(cx);
    let top = div()
        .flex()
        .flex_col()
        .gap_3()
        .child(render_brand_row(colors))
        .child(render_device_card(
            device_name,
            own_peer_id,
            host_pin,
            colors,
            cx,
        ))
        .child(render_nav_list(section, sessions, colors, cx));
    let bottom = render_sidebar_footer(colors, cx);

    div()
        .w(px(244.0))
        .flex_shrink_0()
        .h_full()
        .flex()
        .flex_col()
        .justify_between()
        .p_3()
        .border_r_1()
        .border_color(colors.border)
        .bg(colors.sidebar_bg())
        .child(top)
        .child(bottom)
}

fn render_device_card(
    device_name: &str,
    own_peer_id: &str,
    host_pin: Option<&str>,
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    let display_id = own_peer_id.replace('-', " • ");
    let share_url = format!("airdesk.link/{}", own_peer_id.to_lowercase());
    let pin_copy = host_pin.unwrap_or(own_peer_id).to_owned();
    let copy_btn = icon_button(
        "copy-peer-id",
        "icons/copy.svg",
        14.0,
        colors.muted_foreground,
        colors,
    )
    .on_click(cx.listener(|this, _, _, cx| this.copy_peer_id(cx)));
    let share_btn = icon_button(
        "share-link-id",
        "icons/share.svg",
        14.0,
        colors.muted_foreground,
        colors,
    )
    .on_click(cx.listener(move |this, _, _, cx| this.copy_text(&pin_copy, cx)));

    div()
        .p_3p5()
        .rounded_xl()
        .border_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .shadow_sm()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.muted_foreground)
                .child(device_name.to_owned()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors.foreground)
                        .child(display_id),
                )
                .child(copy_btn),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.muted_foreground)
                        .child(share_url),
                )
                .child(share_btn),
        )
        .children(host_pin.map(|pin_val| render_pin_row(pin_val, colors)))
        .child(render_ready_badge(colors))
}

fn render_pin_row(pin_val: &str, colors: ThemeColors) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .text_xs()
        .text_color(colors.muted_foreground)
        .child(icon_svg("icons/lock.svg", 11.0, colors.muted_foreground))
        .child(format!("PIN: {pin_val}"))
}

fn render_ready_badge(colors: ThemeColors) -> gpui::Div {
    div()
        .mt_1()
        .px_2p5()
        .py_1()
        .rounded_md()
        .bg(colors.success_bg)
        .flex()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .w(px(6.0))
                .h(px(6.0))
                .rounded_full()
                .bg(colors.success),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.success_fg)
                .child(t!("sidebar.ready_badge").into_owned()),
        )
}

fn render_nav_list(
    section: ActiveSection,
    sessions: &[(usize, String, bool)],
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    let mut nav = div().flex().flex_col().gap_0p5();
    for (id, icon_path, key, target) in NAV_ITEMS {
        let item = nav_item(
            id,
            icon_path,
            t!(key).into_owned(),
            section == target,
            colors,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.set_section(target, cx)));
        nav = nav.child(item);
    }

    if !sessions.is_empty() {
        nav = nav.child(render_active_sessions(sessions, colors, cx));
    }
    nav
}
