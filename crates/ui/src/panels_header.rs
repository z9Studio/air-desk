use gpui::{
    Context, ExternalPaths, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use rust_i18n::t;

use crate::primitives::{ButtonVariant, button, icon_button, icon_svg, segmented_tab};
use crate::theme::ThemeColors;
use crate::workspace_view::{ActiveSection, WorkspaceView};

/// Formats the header status badge from the active session or local QUIC host.
#[must_use]
pub fn active_status_pill(view: &WorkspaceView, listen_port: u16, cx: &gpui::App) -> String {
    if let ActiveSection::Session(idx) = view.section
        && let Some(sess) = view.sessions.get(idx)
    {
        let m = sess.read(cx).metrics;
        return format!("Connected • {:.0}ms • {:.0} FPS", m.rtt_ms, m.fps);
    }
    if view.host.is_some() {
        format!("Ready • :{listen_port}")
    } else {
        "Incoming Off".to_owned()
    }
}

/// Renders the `AirDesk` top bar with centered segmented view switch and status pill.
pub fn render_header(
    device_name: &str,
    section: ActiveSection,
    status_text: &str,
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement + use<> {
    let seg_bar = render_segmented_bar(section, colors, cx);
    let status_pill = div()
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
    let bell_btn = icon_button(
        "hdr-bell",
        "icons/bell.svg",
        15.0,
        colors.muted_foreground,
        colors,
    )
    .on_click(cx.listener(|this, _, _, cx| {
        this.palette_open = true;
        cx.notify();
    }));
    let right_box = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap_2p5()
        .child(status_pill)
        .child(bell_btn)
        .child(
            button("theme-toggle-btn", "◐", ButtonVariant::Ghost, false, colors)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_theme(cx))),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.foreground)
                .child(device_name.to_owned()),
        );

    div()
        .h(px(56.0))
        .px_5()
        .bg(colors.surface)
        .border_b_1()
        .border_color(colors.border)
        .flex()
        .items_center()
        .justify_between()
        .child(div().w(px(140.0)))
        .child(seg_bar)
        .child(right_box)
}

fn render_segmented_bar(
    section: ActiveSection,
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    let tabs = [
        ("hdr-dev", "header.devices", ActiveSection::Connect),
        ("hdr-rec", "header.recent", ActiveSection::AddressBook),
        (
            "hdr-files",
            "header.file_transfer",
            ActiveSection::SharedFiles,
        ),
        ("hdr-team", "header.team", ActiveSection::Lan),
    ];
    let mut bar = div()
        .p(px(3.0))
        .rounded_lg()
        .bg(colors.muted_surface)
        .flex()
        .items_center()
        .gap_0p5();
    for (id, key, target) in tabs {
        let tab = segmented_tab(id, t!(key).into_owned(), section == target, colors)
            .on_click(cx.listener(move |this, _, _, cx| this.set_section(target, cx)));
        bar = bar.child(tab);
    }
    bar
}

pub(crate) fn render_sidebar_footer(
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    let drop_box = div()
        .id("airdrop-box")
        .w_full()
        .p_3()
        .rounded_xl()
        .border_1()
        .border_dashed()
        .border_color(colors.border)
        .bg(colors.surface.opacity(0.65))
        .flex()
        .items_center()
        .gap_2p5()
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| this.open_shared_files(cx)))
        .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
            this.handle_external_drop(paths, cx);
        }))
        .child(icon_svg(
            "icons/paperclip.svg",
            16.0,
            colors.muted_foreground,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .text_color(colors.muted_foreground)
                .child(t!("sidebar.drop_hint").into_owned()),
        );
    let enc_row = div()
        .flex()
        .items_center()
        .justify_center()
        .gap_1p5()
        .text_xs()
        .text_color(colors.muted_foreground)
        .child(icon_svg("icons/lock.svg", 12.0, colors.muted_foreground))
        .child(t!("sidebar.encrypted").into_owned());

    div()
        .flex()
        .flex_col()
        .gap_2p5()
        .child(drop_box)
        .child(enc_row)
}

pub(crate) fn render_active_sessions(
    sessions: &[(usize, String, bool)],
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    let mut box_el = div().mt_3().flex().flex_col().gap_0p5().child(
        div()
            .px_2()
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.muted_foreground)
            .child(t!("sidebar.active_sessions").into_owned()),
    );
    for &(idx, ref title, active) in sessions {
        let tab = button(
            ("sess-tab", idx),
            title.clone(),
            ButtonVariant::Ghost,
            active,
            colors,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.select_session(idx, cx)));
        let close = button(
            ("sess-close", idx),
            "✕",
            ButtonVariant::Ghost,
            false,
            colors,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.close_session(idx, cx)));
        box_el = box_el.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(div().flex_1().child(tab))
                .child(close),
        );
    }
    box_el
}
