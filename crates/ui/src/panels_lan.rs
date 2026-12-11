use gpui::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div,
};
use rust_i18n::t;
use vexel_core::DiscoveredPeer;

use crate::primitives::{ButtonVariant, button};
use crate::theme::theme;
use crate::workspace_view::WorkspaceView;

/// Renders peers discovered automatically over mDNS on the local network.
pub fn render_lan_panel(
    peers: &[DiscoveredPeer],
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement {
    let colors = theme(cx);
    let mut root = div().flex().flex_col().gap_3().child(
        div()
            .text_base()
            .text_color(colors.foreground)
            .child(t!("connect.lan_title").into_owned()),
    );

    if peers.is_empty() {
        return root.child(
            div()
                .py_6()
                .text_sm()
                .text_color(colors.muted_foreground)
                .child(t!("connect.lan_empty").into_owned()),
        );
    }

    for (idx, peer) in peers.iter().enumerate() {
        let addr = peer.addr.clone();
        let pid = peer.peer_id.clone();
        let alias = peer.display_name.clone();
        root = root.child(
            div()
                .id(("lan-peer", idx))
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(colors.border)
                .bg(colors.surface)
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_sm()
                                .text_color(colors.foreground)
                                .child(peer.display_name.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(colors.muted_foreground)
                                .child(format!("{}  •  {}", peer.peer_id, peer.addr)),
                        ),
                )
                .child(
                    button(
                        ("lan-conn", idx),
                        t!("connect.card_connect_btn").into_owned(),
                        ButtonVariant::Primary,
                        false,
                        colors,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.connect_lan_peer(&pid, &alias, &addr, cx);
                    })),
                ),
        );
    }
    root
}
