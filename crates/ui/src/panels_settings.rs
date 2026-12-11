use crate::primitives::{ButtonVariant, button, perm_pill, radio_option};
use crate::text_input::TextInput;
use crate::theme::theme;
use crate::workspace_view::WorkspaceView;
use gpui::{
    Context, Entity, IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    div, px,
};
use rust_i18n::t;
use vexel_core::{ThemePreference, VexelConfig};

/// Renders Permissions & Security settings.
pub fn render_security_panel(
    cfg: &VexelConfig,
    password_input: &Entity<TextInput>,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement {
    let colors = theme(cx);
    div()
        .p_5()
        .max_w(px(460.0))
        .rounded_xl()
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
                .child(t!("security.title").into_owned()),
        )
        .child(
            perm_pill(
                "sec-incoming",
                cfg.allow_incoming,
                t!("security.incoming_label").into_owned(),
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_allow_incoming(cx))),
        )
        .child(
            perm_pill(
                "sec-input",
                cfg.allow_keyboard_mouse,
                t!("security.input_label").into_owned(),
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_keyboard_mouse(cx))),
        )
        .child(
            perm_pill(
                "sec-audio",
                cfg.allow_audio,
                t!("security.audio_label").into_owned(),
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_audio_perm(cx))),
        )
        .child(
            perm_pill(
                "sec-clip",
                cfg.allow_clipboard,
                t!("security.clipboard_label").into_owned(),
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle_clipboard_perm(cx))),
        )
        .child(
            div()
                .text_xs()
                .text_color(colors.muted_foreground)
                .child(t!("settings.password_label").into_owned()),
        )
        .child(password_input.clone())
        .child(
            button(
                "sec-save",
                t!("settings.save_btn").into_owned(),
                ButtonVariant::Primary,
                false,
                colors,
            )
            .on_click(cx.listener(|this, _, _, cx| this.save_settings(cx))),
        )
}

/// Renders settings (theme, relay address, and host access password).
pub fn render_settings(
    cfg: &VexelConfig,
    relay_input: &Entity<TextInput>,
    password_input: &Entity<TextInput>,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement {
    let colors = theme(cx);
    div()
        .p_5()
        .max_w(px(440.0))
        .rounded_xl()
        .border_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .flex()
        .flex_col()
        .gap_4()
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
                    .on_click(
                        cx.listener(|this, _, _, cx| this.set_theme(ThemePreference::System, cx)),
                    ),
                )
                .child(
                    radio_option(
                        "theme-light",
                        cfg.theme == ThemePreference::Light,
                        t!("theme.light").into_owned(),
                        colors,
                    )
                    .on_click(
                        cx.listener(|this, _, _, cx| this.set_theme(ThemePreference::Light, cx)),
                    ),
                )
                .child(
                    radio_option(
                        "theme-dark",
                        cfg.theme == ThemePreference::Dark,
                        t!("theme.dark").into_owned(),
                        colors,
                    )
                    .on_click(
                        cx.listener(|this, _, _, cx| this.set_theme(ThemePreference::Dark, cx)),
                    ),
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
                    div()
                        .text_sm()
                        .text_color(colors.muted_foreground)
                        .child(t!("settings.password_label").into_owned()),
                )
                .child(password_input.clone())
                .child(
                    button(
                        "save-relay",
                        t!("settings.save_btn").into_owned(),
                        ButtonVariant::Primary,
                        false,
                        colors,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.save_settings(cx))),
                ),
        )
}
