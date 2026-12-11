use gpui::{
    Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};

use crate::device_art::render_airdesk_logo;
use crate::primitives::{ButtonVariant, button, icon_button, icon_svg};
use crate::theme::{ThemeColors, theme};
use crate::workspace_view::{ActiveSection, WorkspaceView};

/// Renders Image 3's unified top tab bar when a remote session is active full-bleed.
pub(crate) fn render_session_topbar(
    device_name: &str,
    sessions: &[(usize, String, bool)],
    status_text: &str,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement + use<> {
    let colors = theme(cx);
    let pad_left = if cfg!(target_os = "macos") {
        px(68.0)
    } else {
        px(12.0)
    };
    let left = div()
        .flex()
        .items_center()
        .gap_4()
        .child(render_topbar_brand(colors))
        .child(render_topbar_tabs(sessions, colors, cx));

    div()
        .h(px(52.0))
        .pl(pad_left)
        .pr_5()
        .bg(colors.surface)
        .border_b_1()
        .border_color(colors.border)
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(left)
        .child(render_topbar_right(device_name, status_text, colors, cx))
}

fn render_topbar_brand(colors: ThemeColors) -> gpui::Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap_2()
        .child(render_airdesk_logo(colors))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors.foreground)
                        .child("AirDesk"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.muted_foreground)
                        .child("v1.2"),
                ),
        )
}

fn render_topbar_tabs(
    sessions: &[(usize, String, bool)],
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    let devices_tab = div()
        .id("st-devices")
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap_1p5()
        .px_3()
        .py_1()
        .rounded_lg()
        .bg(colors.muted_surface)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors.foreground)
        .cursor_pointer()
        .hover(move |s| s.bg(colors.surface_hover))
        .on_click(cx.listener(|this, _, _, cx| this.set_section(ActiveSection::Connect, cx)))
        .child(icon_svg("icons/home.svg", 13.0, colors.muted_foreground))
        .child("Devices");

    let mut tabs = div().flex().items_center().gap_1p5().child(devices_tab);
    for &(idx, ref title, active) in sessions {
        let mut pill = div()
            .id(("st-tab", idx))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1p5()
            .px_3()
            .py_1()
            .rounded_lg()
            .text_xs()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.select_session(idx, cx)));
        if active {
            pill = pill
                .bg(colors.surface)
                .border_1()
                .border_color(colors.border)
                .shadow_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.foreground)
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded_full()
                        .bg(colors.success),
                );
        } else {
            pill = pill
                .bg(colors.muted_surface)
                .text_color(colors.muted_foreground);
        }
        let close = div()
            .id(("st-close", idx))
            .px_1()
            .text_xs()
            .text_color(colors.muted_foreground)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.close_session(idx, cx)))
            .child("✕");
        tabs = tabs.child(pill.child(title.clone()).child(close));
    }
    tabs.child(
        button("st-plus", "+", ButtonVariant::Ghost, false, colors)
            .on_click(cx.listener(|this, _, _, cx| this.set_section(ActiveSection::Connect, cx))),
    )
}

fn render_topbar_right(
    device_name: &str,
    status_text: &str,
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    let status_pill = div()
        .flex_shrink_0()
        .px_3()
        .py_1()
        .rounded_full()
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
                .child(status_text.to_owned()),
        );

    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap_2p5()
        .child(status_pill)
        .child(icon_svg("icons/lock.svg", 13.0, colors.muted_foreground))
        .child(
            icon_button(
                "st-bell",
                "icons/bell.svg",
                15.0,
                colors.muted_foreground,
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.palette_open = true;
                cx.notify();
            })),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.foreground)
                .child(device_name.to_owned()),
        )
}
