use gpui::{
    Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px, uniform_list,
};
use rust_i18n::t;
use vexel_core::{ThemePreference, VexelConfig, format_unix_timestamp};

use crate::primitives::{ButtonVariant, button, radio_option};
use crate::remote_session::RemoteSessionView;
use crate::text_input::TextInput;
use crate::theme::theme;
use crate::workspace_view::WorkspaceView;

/// Renders the fuzzy-searchable SQLite address book.
pub fn render_address_book(
    all_empty: bool,
    filtered_count: usize,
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
            "peers-list",
            filtered_count,
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                let colors = theme(cx);
                this.filtered_peers()[range]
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
    let pid = p.peer_id.clone();
    let ep = p.endpoint.clone();
    let alias = p.alias.clone();
    let ts = format_unix_timestamp(p.last_connected_at);

    div().pb_2().child(
        div()
            .id(("ab-row", uid))
            .flex()
            .items_center()
            .justify_between()
            .px_3()
            .py_2()
            .rounded_md()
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
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        button(
                            ("ab-pin", uid),
                            if p.pinned { "★" } else { "☆" },
                            ButtonVariant::Ghost,
                            p.pinned,
                            colors,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_pin(id, cx);
                        })),
                    )
                    .child(
                        button(
                            ("ab-conn", uid),
                            t!("connect.connect_btn").into_owned(),
                            ButtonVariant::Primary,
                            false,
                            colors,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.connect_saved_peer(&pid, &alias, &ep, cx);
                        })),
                    )
                    .child(
                        button(("ab-del", uid), "✕", ButtonVariant::Ghost, false, colors).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.delete_peer(id, cx);
                            }),
                        ),
                    ),
            ),
    )
}

/// Renders settings (theme and relay address).
pub fn render_settings(
    cfg: &VexelConfig,
    relay_input: &Entity<TextInput>,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement {
    let colors = theme(cx);
    div()
        .flex()
        .flex_col()
        .gap_4()
        .max_w(px(420.0))
        .child(
            div()
                .text_base()
                .text_color(colors.foreground)
                .child(t!("settings.title").into_owned()),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .text_color(colors.muted_foreground)
                        .child(t!("settings.theme_label").into_owned()),
                )
                .child(
                    radio_option(
                        "theme-system",
                        cfg.theme == ThemePreference::System,
                        t!("theme.system").into_owned(),
                        colors,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_theme(ThemePreference::System, cx);
                    })),
                )
                .child(
                    radio_option(
                        "theme-light",
                        cfg.theme == ThemePreference::Light,
                        t!("theme.light").into_owned(),
                        colors,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_theme(ThemePreference::Light, cx);
                    })),
                )
                .child(
                    radio_option(
                        "theme-dark",
                        cfg.theme == ThemePreference::Dark,
                        t!("theme.dark").into_owned(),
                        colors,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_theme(ThemePreference::Dark, cx);
                    })),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .text_color(colors.muted_foreground)
                        .child(t!("settings.relay_label").into_owned()),
                )
                .child(relay_input.clone())
                .child(
                    button(
                        "save-relay",
                        t!("settings.save_btn").into_owned(),
                        ButtonVariant::Primary,
                        false,
                        colors,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.save_relay_setting(cx))),
                ),
        )
}

/// Renders the active remote session entity view.
#[must_use]
pub fn render_active_session(session: &Entity<RemoteSessionView>) -> impl IntoElement {
    div().flex_1().min_h_0().child(session.clone())
}
