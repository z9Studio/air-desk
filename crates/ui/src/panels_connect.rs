use gpui::prelude::FluentBuilder as _;
use gpui::{
    Context, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use rust_i18n::t;
use vexel_core::{DiscoveredPeer, PeerRecord, VexelConfig};

use crate::panels_cards::{render_lan_card, render_loopback_card, render_saved_card};
use crate::panels_modals::render_add_card;
use crate::primitives::{icon_button, icon_svg, perm_pill};
use crate::text_input::TextInput;
use crate::theme::theme;
use crate::workspace_view::WorkspaceView;

/// Renders the centered `AirDesk` connect search bar, permission pills, and 3-column device grid.
#[allow(clippy::too_many_arguments)]
pub fn render_devices_panel(
    cfg: &VexelConfig,
    target_input: &Entity<TextInput>,
    password_input: &Entity<TextInput>,
    alias_input: &Entity<TextInput>,
    show_options: bool,
    lan_peers: &[DiscoveredPeer],
    saved_peers: &[PeerRecord],
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement {
    let colors = theme(cx);
    let search_bar = render_search_and_perms(
        cfg,
        target_input,
        password_input,
        alias_input,
        show_options,
        colors,
        cx,
    );

    let mut grid = div().w_full().grid().grid_cols(3).gap_4();
    grid = grid.child(render_loopback_card(&cfg.device_name, colors, cx));
    for (idx, peer) in lan_peers.iter().enumerate() {
        grid = grid.child(render_lan_card(idx, peer, colors, cx));
    }
    for peer in saved_peers
        .iter()
        .filter(|p| !lan_peers.iter().any(|l| l.peer_id == p.peer_id))
    {
        grid = grid.child(render_saved_card(peer, colors, cx));
    }
    grid = grid.child(render_add_card(colors, cx));

    div()
        .flex()
        .flex_col()
        .gap_6()
        .w_full()
        .child(search_bar)
        .child(grid)
}

fn render_search_and_perms(
    cfg: &VexelConfig,
    target_input: &Entity<TextInput>,
    password_input: &Entity<TextInput>,
    alias_input: &Entity<TextInput>,
    show_options: bool,
    colors: crate::theme::ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement + use<> {
    let lock_tint = if show_options {
        colors.accent
    } else {
        colors.muted_foreground
    };
    let lock_btn = icon_button("toggle-pw-opts", "icons/lock.svg", 14.0, lock_tint, colors)
        .on_click(cx.listener(|this, _, _, cx| this.toggle_connect_options(cx)));

    div()
        .max_w(px(560.0))
        .w_full()
        .mx_auto()
        .mt_1()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .w_full()
                .h(px(46.0))
                .pl_4()
                .pr(px(5.0))
                .rounded_full()
                .border_1()
                .border_color(colors.border)
                .bg(colors.surface)
                .shadow_sm()
                .flex()
                .items_center()
                .gap_2()
                .child(icon_svg("icons/search.svg", 15.0, colors.muted_foreground))
                .child(div().flex_1().min_w_0().child(target_input.clone()))
                .child(lock_btn)
                .child(
                    div()
                        .id("connect-submit")
                        .flex_shrink_0()
                        .px_4()
                        .py_1p5()
                        .rounded_full()
                        .bg(colors.accent)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.accent_foreground)
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.submit_connect(cx)))
                        .child(t!("connect.connect_btn").into_owned()),
                ),
        )
        .when(show_options, |el| {
            el.child(
                div()
                    .flex()
                    .gap_2()
                    .child(div().flex_1().child(password_input.clone()))
                    .child(div().flex_1().child(alias_input.clone())),
            )
        })
        .child(render_perm_row(cfg, colors, cx))
}

fn render_perm_row(
    cfg: &VexelConfig,
    colors: crate::theme::ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap_2()
        .child(
            div()
                .text_xs()
                .text_color(colors.muted_foreground)
                .child(t!("connect.allow_remote").into_owned()),
        )
        .child(
            perm_pill(
                "perm-ctrl",
                cfg.allow_incoming,
                t!("connect.perm_control").into_owned(),
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_allow_incoming(cx))),
        )
        .child(
            perm_pill(
                "perm-input",
                cfg.allow_keyboard_mouse,
                t!("connect.perm_input").into_owned(),
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_keyboard_mouse(cx))),
        )
        .child(
            perm_pill(
                "perm-audio",
                cfg.allow_audio,
                t!("connect.perm_audio").into_owned(),
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_audio_perm(cx))),
        )
        .child(
            perm_pill(
                "perm-clip",
                cfg.allow_clipboard,
                t!("connect.perm_clipboard").into_owned(),
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_clipboard_perm(cx))),
        )
}
