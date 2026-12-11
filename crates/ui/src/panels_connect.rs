use gpui::{
    Context, Entity, IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    div, px,
};
use rust_i18n::t;

use crate::primitives::{ButtonVariant, button};
use crate::text_input::TextInput;
use crate::theme::theme;
use crate::workspace_view::{ActiveSection, WorkspaceView};

/// Renders the left navigation sidebar with host identity, nav items, and active remote tabs.
pub fn render_sidebar(
    own_peer_id: &str,
    listen_port: u16,
    section: ActiveSection,
    sessions: &[(usize, String, bool)],
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement {
    let colors = theme(cx);
    let mut root = div()
        .w(px(230.0))
        .h_full()
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .border_r_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .child(
            div()
                .px_2()
                .py_1()
                .text_lg()
                .text_color(colors.foreground)
                .child(t!("app.title").into_owned()),
        )
        .child(
            div()
                .mx_1()
                .mb_2()
                .p_2()
                .rounded_md()
                .border_1()
                .border_color(colors.border)
                .bg(colors.background)
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.muted_foreground)
                        .child(t!("connect.peer_id_label").into_owned()),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(colors.accent)
                        .child(own_peer_id.to_owned()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.muted_foreground)
                        .child(format!("QUIC :{listen_port}")),
                ),
        )
        .child(nav_btn(
            "nav-connect",
            t!("sidebar.connect").into_owned(),
            section == ActiveSection::Connect,
            ActiveSection::Connect,
            colors,
            cx,
        ))
        .child(nav_btn(
            "nav-lan",
            t!("sidebar.lan").into_owned(),
            section == ActiveSection::Lan,
            ActiveSection::Lan,
            colors,
            cx,
        ))
        .child(nav_btn(
            "nav-ab",
            t!("sidebar.address_book").into_owned(),
            section == ActiveSection::AddressBook,
            ActiveSection::AddressBook,
            colors,
            cx,
        ))
        .child(nav_btn(
            "nav-settings",
            t!("sidebar.settings").into_owned(),
            section == ActiveSection::Settings,
            ActiveSection::Settings,
            colors,
            cx,
        ));

    if !sessions.is_empty() {
        root = root.child(
            div()
                .mt_3()
                .px_2()
                .text_xs()
                .text_color(colors.muted_foreground)
                .child(t!("sidebar.active_sessions").into_owned()),
        );
        for (idx, title, active) in sessions {
            root = root.child(session_tab_row(*idx, title.clone(), *active, colors, cx));
        }
    }

    root
}

fn session_tab_row(
    idx: usize,
    title: String,
    active: bool,
    colors: crate::theme::ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(
            div().flex_1().child(
                button(
                    ("sess-tab", idx),
                    title,
                    ButtonVariant::Ghost,
                    active,
                    colors,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.select_session(idx, cx))),
            ),
        )
        .child(
            button(
                ("sess-close", idx),
                "✕",
                ButtonVariant::Ghost,
                false,
                colors,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.close_session(idx, cx))),
        )
}

fn nav_btn(
    id: &'static str,
    label: String,
    selected: bool,
    target: ActiveSection,
    colors: crate::theme::ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement {
    button(id, label, ButtonVariant::Ghost, selected, colors)
        .on_click(cx.listener(move |this, _, _, cx| this.set_section(target, cx)))
}

/// Renders the quick-connect card and loopback demo launcher.
pub fn render_connect_panel(
    target_input: &Entity<TextInput>,
    password_input: &Entity<TextInput>,
    alias_input: &Entity<TextInput>,
    own_peer_id: &str,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement {
    let colors = theme(cx);
    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .p_4()
                .rounded_lg()
                .border_1()
                .border_color(colors.border)
                .bg(colors.surface)
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_base()
                        .text_color(colors.foreground)
                        .child(t!("connect.host_card").into_owned()),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(colors.muted_foreground)
                        .child(format!(
                            "Peer ID: {own_peer_id}  •  TLS 1.3 + Ed25519 Verified"
                        )),
                )
                .child(
                    div().flex().gap_2().child(
                        button(
                            "launch-loopback",
                            t!("connect.loopback_btn").into_owned(),
                            ButtonVariant::Primary,
                            false,
                            colors,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.launch_loopback(cx))),
                    ),
                ),
        )
        .child(
            div()
                .p_4()
                .rounded_lg()
                .border_1()
                .border_color(colors.border)
                .bg(colors.surface)
                .flex()
                .flex_col()
                .gap_3()
                .child(target_input.clone())
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(div().flex_1().child(password_input.clone()))
                        .child(div().flex_1().child(alias_input.clone())),
                )
                .child(
                    div().flex().child(
                        button(
                            "connect-submit",
                            t!("connect.connect_btn").into_owned(),
                            ButtonVariant::Primary,
                            false,
                            colors,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.submit_connect(cx))),
                    ),
                ),
        )
}
