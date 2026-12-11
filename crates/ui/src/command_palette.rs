use gpui::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px, rgba,
};
use rust_i18n::t;

use crate::primitives::{ButtonVariant, button};
use crate::theme::{ThemeColors, theme};
use crate::workspace_view::{ActiveSection, WorkspaceView};

/// Renders the pure-GPUI Command Palette modal overlay (`Cmd/Ctrl+K`).
pub fn render_command_palette(cx: &mut Context<'_, WorkspaceView>) -> impl IntoElement {
    let colors = theme(cx);
    let actions = render_palette_actions(colors, cx);

    div()
        .id("command-palette-backdrop")
        .absolute()
        .inset_0()
        .bg(rgba(0x0000_0080))
        .flex()
        .items_center()
        .justify_center()
        .on_click(cx.listener(|this, _, _, cx| this.close_palette(cx)))
        .child(
            div()
                .id("command-palette-card")
                .w(px(420.0))
                .p_4()
                .rounded_lg()
                .border_1()
                .border_color(colors.border)
                .bg(colors.surface)
                .flex()
                .flex_col()
                .gap_3()
                .on_click(|_, _, _| {})
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_base()
                                .text_color(colors.foreground)
                                .child(t!("command.palette_title").into_owned()),
                        )
                        .child(
                            button("cmd-close", "✕", ButtonVariant::Ghost, false, colors)
                                .on_click(cx.listener(|this, _, _, cx| this.close_palette(cx))),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.muted_foreground)
                        .child(t!("command.palette_hint").into_owned()),
                )
                .child(actions),
        )
}

fn render_palette_actions(
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement + use<> {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            button(
                "cmd-loopback",
                t!("connect.loopback_btn").into_owned(),
                ButtonVariant::Ghost,
                false,
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.launch_loopback(cx);
                this.close_palette(cx);
            })),
        )
        .child(section_cmd(
            "cmd-lan",
            t!("sidebar.team_lan").into_owned(),
            ActiveSection::Lan,
            colors,
            cx,
        ))
        .child(section_cmd(
            "cmd-ab",
            t!("sidebar.recent").into_owned(),
            ActiveSection::AddressBook,
            colors,
            cx,
        ))
        .child(section_cmd(
            "cmd-settings",
            t!("sidebar.preferences").into_owned(),
            ActiveSection::Settings,
            colors,
            cx,
        ))
        .child(
            button(
                "cmd-theme",
                t!("theme.toggle").into_owned(),
                ButtonVariant::Ghost,
                false,
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_theme(cx);
                this.close_palette(cx);
            })),
        )
}

fn section_cmd(
    id: &'static str,
    label: String,
    section: ActiveSection,
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement + use<> {
    button(id, label, ButtonVariant::Ghost, false, colors).on_click(cx.listener(
        move |this, _, _, cx| {
            this.set_section(section, cx);
            this.close_palette(cx);
        },
    ))
}
