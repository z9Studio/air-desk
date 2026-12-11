use gpui::{
    Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, uniform_list,
};
use rust_i18n::t;
use vexel_core::format_unix_timestamp;

use crate::primitives::{ButtonVariant, button};
use crate::remote_session::RemoteSessionView;
use crate::text_input::TextInput;
use crate::theme::theme;
use crate::workspace_view::WorkspaceView;

/// Renders the fuzzy-searchable SQLite address book (or Favorites when `favorites_only`).
pub fn render_address_book(
    all_empty: bool,
    filtered_count: usize,
    favorites_only: bool,
    search_input: &Entity<TextInput>,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement {
    let colors = theme(cx);
    let body = if all_empty {
        div()
            .py_6()
            .text_sm()
            .text_color(colors.muted_foreground)
            .child(t!("address_book.empty").into_owned())
            .into_any_element()
    } else if filtered_count == 0 {
        div()
            .py_6()
            .text_sm()
            .text_color(colors.muted_foreground)
            .child(t!("address_book.no_matches").into_owned())
            .into_any_element()
    } else {
        uniform_list(
            if favorites_only {
                "fav-list"
            } else {
                "peers-list"
            },
            filtered_count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let colors = theme(cx);
                let slice: Vec<_> = if favorites_only {
                    this.favorite_peers()
                } else {
                    this.filtered_peers().iter().collect()
                };
                slice[range]
                    .iter()
                    .map(|p| render_peer_row(p, colors, cx))
                    .collect()
            }),
        )
        .flex_1()
        .size_full()
        .into_any_element()
    };

    div()
        .flex()
        .flex_col()
        .gap_3()
        .flex_1()
        .min_h_0()
        .child(search_input.clone())
        .child(body)
}

fn render_peer_row(
    p: &vexel_core::PeerRecord,
    colors: crate::theme::ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    let id = p.id;
    let uid = u64::try_from(id).unwrap_or_default();
    let (pid, ep, alias, mac, ep_wake) = (
        p.peer_id.clone(),
        p.endpoint.clone(),
        p.alias.clone(),
        p.mac_addr.clone(),
        p.endpoint.clone(),
    );
    let has_mac = !mac.is_empty();
    let ts = format_unix_timestamp(p.last_connected_at);
    let mut actions = div().flex().gap_2().child(
        button(
            ("ab-pin", uid),
            if p.pinned { "★" } else { "☆" },
            ButtonVariant::Ghost,
            p.pinned,
            colors,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.toggle_pin(id, cx))),
    );
    if has_mac {
        actions = actions.child(
            button(
                ("ab-wake", uid),
                t!("connect.wake_btn").into_owned(),
                ButtonVariant::Secondary,
                false,
                colors,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.wake_peer(&mac, &ep_wake, cx))),
        );
    }
    actions = actions
        .child(
            button(
                ("ab-conn", uid),
                t!("connect.card_connect_btn").into_owned(),
                ButtonVariant::Primary,
                false,
                colors,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.connect_saved_peer(&pid, &alias, &ep, cx);
            })),
        )
        .child(
            button(("ab-del", uid), "✕", ButtonVariant::Ghost, false, colors)
                .on_click(cx.listener(move |this, _, _, cx| this.delete_peer(id, cx))),
        );

    div().pb_2().child(
        div()
            .id(("ab-row", uid))
            .flex()
            .items_center()
            .justify_between()
            .px_3()
            .py_2()
            .rounded_xl()
            .border_1()
            .border_color(colors.border)
            .bg(colors.surface)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_sm()
                            .text_color(colors.foreground)
                            .child(p.alias.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(colors.muted_foreground)
                            .child(format!("{}  •  {}  •  {ts}", p.peer_id, p.endpoint)),
                    ),
            )
            .child(actions),
    )
}

/// Renders the active remote session entity view.
#[must_use]
pub fn render_active_session(session: &Entity<RemoteSessionView>) -> impl IntoElement {
    div().flex_1().min_h_0().child(session.clone())
}
