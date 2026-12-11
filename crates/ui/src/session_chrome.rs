use gpui::{
    Context, IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px,
};
use rust_i18n::t;
use vexel_core::SessionMetrics;
use vexel_proto::FileEntry;

use crate::primitives::{ButtonVariant, button};
use crate::remote_session::RemoteSessionView;
use crate::theme::theme;

/// Renders the top HUD toolbar (FPS, RTT, Mbps, transport badge, keyframe & file drawer buttons).
pub(crate) fn render_session_toolbar(
    metrics: SessionMetrics,
    files_open: bool,
    cx: &mut Context<'_, RemoteSessionView>,
) -> impl IntoElement + use<> {
    let colors = theme(cx);
    let hud = format!(
        "{} | {}x{} | {:.0} FPS | {:.1} ms | {:.2} Mbps",
        metrics.transport.label(),
        metrics.width,
        metrics.height,
        metrics.fps,
        metrics.rtt_ms,
        metrics.mbps
    );

    div()
        .flex()
        .items_center()
        .justify_between()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .child(
            div()
                .text_xs()
                .text_color(colors.muted_foreground)
                .child(hud),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    button(
                        "sess-keyframe",
                        t!("session.keyframe").into_owned(),
                        ButtonVariant::Ghost,
                        false,
                        colors,
                    )
                    .on_click(cx.listener(|this, _, _, _| this.request_keyframe())),
                )
                .child(
                    button(
                        "sess-clip",
                        t!("session.push_clip").into_owned(),
                        ButtonVariant::Ghost,
                        false,
                        colors,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.push_clipboard(cx))),
                )
                .child(
                    button(
                        "sess-files",
                        t!("session.files").into_owned(),
                        ButtonVariant::Ghost,
                        files_open,
                        colors,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_files(cx))),
                ),
        )
}

/// Renders the side panel showing remote directory entries over the QUIC `FileTransfer` stream.
pub(crate) fn render_files_drawer(
    entries: &[FileEntry],
    cx: &Context<'_, RemoteSessionView>,
) -> impl IntoElement {
    let colors = theme(cx);
    let mut list = div()
        .w(px(280.0))
        .h_full()
        .border_l_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_sm()
                .text_color(colors.foreground)
                .child(t!("session.files_title").into_owned()),
        );
    for entry in entries.iter().take(40) {
        let prefix = if entry.is_dir { "[DIR] " } else { "" };
        list = list.child(
            div()
                .text_xs()
                .text_color(colors.muted_foreground)
                .child(format!("{prefix}{}", entry.name)),
        );
    }
    list
}

/// Renders centered status text before the first remote frame arrives.
pub(crate) fn render_session_placeholder(
    status: String,
    colors: crate::theme::ThemeColors,
) -> gpui::AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_sm()
        .text_color(colors.muted_foreground)
        .child(status)
        .into_any_element()
}
