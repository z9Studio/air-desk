use gpui::{
    Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use rust_i18n::t;
use vexel_core::{DiscoveredPeer, PeerRecord};

use crate::device_art::{DeviceArt, render_device_art};
use crate::primitives::{ButtonVariant, button, icon_button};
use crate::theme::ThemeColors;
use crate::workspace_view::WorkspaceView;

fn copy_icon_btn(id: impl Into<gpui::ElementId>, colors: ThemeColors) -> gpui::Stateful<gpui::Div> {
    icon_button(id, "icons/copy.svg", 13.0, colors.muted_foreground, colors)
}

pub(crate) fn render_loopback_card(
    device_name: &str,
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement + use<> {
    let copy_btn = copy_icon_btn("loop-copy", colors)
        .on_click(cx.listener(|this, _, _, cx| this.copy_peer_id(cx)));
    let go_btn = button(
        "launch-loopback",
        t!("connect.loopback_btn").into_owned(),
        ButtonVariant::Secondary,
        false,
        colors,
    )
    .on_click(cx.listener(|this, _, _, cx| this.launch_loopback(cx)));

    card_shell("card-loopback", colors)
        .child(card_header(
            format!("{device_name} (Loopback)"),
            "MacBook Pro • 127.0.0.1".to_owned(),
            colors,
        ))
        .child(render_device_art(DeviceArt::MacBook, colors))
        .child(card_footer(
            status_dot_label("Ready • Loopback", true, colors),
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(copy_btn)
                .child(go_btn),
        ))
}

pub(crate) fn render_lan_card(
    idx: usize,
    peer: &DiscoveredPeer,
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement + use<> {
    let (pid, pid_copy, alias, addr) = (
        peer.peer_id.clone(),
        peer.peer_id.clone(),
        peer.display_name.clone(),
        peer.addr.clone(),
    );
    let copy_btn = copy_icon_btn(("lan-cp", idx), colors)
        .on_click(cx.listener(move |this, _, _, cx| this.copy_text(&pid_copy, cx)));
    let go_btn = button(
        ("lan-go", idx),
        t!("connect.card_connect_btn").into_owned(),
        ButtonVariant::Secondary,
        false,
        colors,
    )
    .on_click(cx.listener(move |this, _, _, cx| this.connect_lan_peer(&pid, &alias, &addr, cx)));

    card_shell(("card-lan", idx), colors)
        .child(card_header(
            peer.display_name.clone(),
            format!("LAN Peer • {}", peer.peer_id),
            colors,
        ))
        .child(render_device_art(
            DeviceArt::from_label(&peer.display_name),
            colors,
        ))
        .child(card_footer(
            status_dot_label("Online • LAN", true, colors),
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(copy_btn)
                .child(go_btn),
        ))
}

pub(crate) fn render_saved_card(
    peer: &PeerRecord,
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement + use<> {
    let id = peer.id;
    let uid = u64::try_from(id).unwrap_or_default();
    let (pid, alias, ep) = (
        peer.peer_id.clone(),
        peer.alias.clone(),
        peer.endpoint.clone(),
    );
    let sub = if peer.endpoint.is_empty() {
        peer.peer_id.clone()
    } else {
        format!("{} • {}", peer.peer_id, peer.endpoint)
    };
    let pin_btn = button(
        ("sv-pin", uid),
        if peer.pinned { "★" } else { "☆" },
        ButtonVariant::Ghost,
        peer.pinned,
        colors,
    )
    .on_click(cx.listener(move |this, _, _, cx| this.toggle_pin(id, cx)));
    let go_btn = button(
        ("sv-go", uid),
        t!("connect.card_connect_btn").into_owned(),
        ButtonVariant::Secondary,
        false,
        colors,
    )
    .on_click(cx.listener(move |this, _, _, cx| this.connect_saved_peer(&pid, &alias, &ep, cx)));
    let del_btn = button(("sv-del", uid), "✕", ButtonVariant::Ghost, false, colors)
        .on_click(cx.listener(move |this, _, _, cx| this.delete_peer(id, cx)));

    card_shell(("card-saved", uid), colors)
        .child(card_header(peer.alias.clone(), sub, colors))
        .child(render_device_art(
            DeviceArt::from_label(&peer.alias),
            colors,
        ))
        .child(card_footer(
            status_dot_label("Saved", false, colors),
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(pin_btn)
                .child(go_btn)
                .child(del_btn),
        ))
}

pub(crate) fn render_add_card(
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement + use<> {
    div()
        .id("card-add-computer")
        .p_4()
        .min_h(px(210.0))
        .rounded(px(14.0))
        .border_1()
        .border_dashed()
        .border_color(colors.border)
        .bg(colors.surface.opacity(0.6))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1p5()
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| this.copy_peer_id(cx)))
        .child(
            div()
                .text_2xl()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.accent)
                .child("+"),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.foreground)
                .child(t!("connect.add_computer").into_owned()),
        )
        .child(muted_xs(t!("connect.add_subtitle").into_owned(), colors))
        .child(muted_xs(t!("connect.add_platforms").into_owned(), colors))
}

fn muted_xs(text: impl Into<gpui::SharedString>, colors: ThemeColors) -> gpui::Div {
    div()
        .text_xs()
        .text_color(colors.muted_foreground)
        .child(text.into())
}

fn card_shell(id: impl Into<gpui::ElementId>, colors: ThemeColors) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .p_4()
        .min_h(px(210.0))
        .rounded(px(14.0))
        .border_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .shadow_sm()
        .flex()
        .flex_col()
        .justify_between()
        .gap_2()
}

fn card_header(title: String, subtitle: String, colors: ThemeColors) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.foreground)
                .child(title),
        )
        .child(muted_xs(subtitle, colors))
}

fn card_footer(left: gpui::Div, right: gpui::Div) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(left)
        .child(right)
}

fn status_dot_label(text: &'static str, online: bool, colors: ThemeColors) -> gpui::Div {
    let dot = if online {
        colors.success
    } else {
        colors.muted_foreground
    };
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(dot))
        .child(muted_xs(text, colors))
}
