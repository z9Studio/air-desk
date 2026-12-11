use gpui::{
    Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use rust_i18n::t;
use vexel_proto::FileEntry;

use crate::primitives::{ButtonVariant, button, icon_svg};
use crate::remote_session::RemoteSessionView;
use crate::theme::{ThemeColors, theme};

fn pill_action(
    id: &'static str,
    icon_path: &'static str,
    label: String,
    active: bool,
    danger: bool,
    colors: ThemeColors,
) -> gpui::Stateful<gpui::Div> {
    let fg = match (danger, active) {
        (true, _) => colors.danger,
        (false, true) => colors.accent,
        (false, false) => colors.foreground,
    };
    let bg = if active {
        colors.muted_surface
    } else {
        colors.surface.opacity(0.0)
    };
    div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap_1p5()
        .px_3()
        .py_1p5()
        .rounded_full()
        .bg(bg)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .hover(move |s| s.bg(colors.surface_hover))
        .child(icon_svg(icon_path, 14.0, fg))
        .child(label)
}

/// Renders Image 3's floating translucent control capsule centered near the top of the canvas.
pub(crate) fn render_floating_pill(
    monitor_count: usize,
    active_monitor: u8,
    files_open: bool,
    audio_muted: bool,
    target_fps: u8,
    cx: &mut Context<'_, RemoteSessionView>,
) -> gpui::Div {
    let colors = theme(cx);
    let disp_label = if monitor_count > 1 {
        format!("{} {}", t!("session.pill_display"), active_monitor + 1)
    } else {
        t!("session.pill_display").into_owned()
    };
    let item = |id, icon, lbl, active, danger| pill_action(id, icon, lbl, active, danger, colors);
    let pill = div()
        .id("floating-session-pill")
        .occlude()
        .px_2()
        .py_1()
        .rounded_full()
        .border_1()
        .border_color(colors.border)
        .bg(colors.surface.opacity(0.94))
        .shadow_lg()
        .flex()
        .items_center()
        .gap_1()
        .child(
            item("fp-disp", "icons/monitor.svg", disp_label, false, false)
                .on_click(cx.listener(|this, _, _, cx| this.cycle_monitor(cx))),
        )
        .child(
            item(
                "fp-files",
                "icons/paperclip.svg",
                t!("session.pill_airdrop").into_owned(),
                files_open,
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_files(cx))),
        )
        .child(
            item(
                "fp-audio",
                "icons/volume.svg",
                t!("session.pill_audio").into_owned(),
                !audio_muted,
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_mute(cx))),
        )
        .child(
            item(
                "fp-clip",
                "icons/copy.svg",
                t!("session.pill_clipboard").into_owned(),
                false,
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| this.push_clipboard(cx))),
        )
        .child(
            item(
                "fp-priv",
                "icons/shield.svg",
                format!("{target_fps} FPS"),
                false,
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_fps(cx))),
        )
        .child(div().w(px(1.0)).h(px(16.0)).bg(colors.border))
        .child(
            item(
                "fp-end",
                "icons/lock.svg",
                t!("session.pill_end").into_owned(),
                false,
                true,
            )
            .on_click(cx.listener(|this, _, _, cx| this.request_end_session(cx))),
        );

    div()
        .absolute()
        .top(px(14.0))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(pill)
}

/// Renders interactive remote file drawer with directory traversal, upload, and download.
pub(crate) fn render_files_drawer(
    remote_path: &str,
    entries: &[FileEntry],
    cx: &mut Context<'_, RemoteSessionView>,
) -> impl IntoElement + use<> {
    let colors = theme(cx);
    let hdr = div()
        .flex()
        .items_center()
        .justify_between()
        .gap_1()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.foreground)
                .child(format!("{}: {remote_path}", t!("session.files_title"))),
        )
        .child(
            button(
                "rf-up",
                t!("session.up_dir").into_owned(),
                ButtonVariant::Ghost,
                false,
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| this.up_remote_dir(cx))),
        )
        .child(
            button(
                "rf-upload",
                t!("session.upload").into_owned(),
                ButtonVariant::Primary,
                false,
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| this.prompt_upload(cx))),
        );

    let mut list = div()
        .w(px(310.0))
        .h_full()
        .border_l_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .p_3()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(hdr);

    for (idx, entry) in entries.iter().take(40).enumerate() {
        let name = entry.name.clone();
        let is_dir = entry.is_dir;
        let lbl = if is_dir {
            "Open".to_owned()
        } else {
            t!("session.download").into_owned()
        };
        let row_btn = button(("rf-act", idx), lbl, ButtonVariant::Ghost, false, colors).on_click(
            cx.listener(move |this, _, _, cx| {
                if is_dir {
                    this.enter_remote_dir(&name, cx);
                } else {
                    this.prompt_download(&name, cx);
                }
            }),
        );
        let text = if is_dir {
            format!("📁 {}", entry.name)
        } else {
            entry.name.clone()
        };
        let label_el = div()
            .flex_1()
            .min_w_0()
            .text_xs()
            .text_color(colors.foreground)
            .child(text);
        list = list.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_1()
                .child(label_el)
                .child(row_btn),
        );
    }
    list
}

/// Renders centered status text before the first remote frame arrives.
pub(crate) fn render_session_placeholder(status: String, colors: ThemeColors) -> gpui::AnyElement {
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
