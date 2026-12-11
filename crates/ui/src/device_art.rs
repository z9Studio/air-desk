use gpui::{
    FontWeight, IntoElement, ParentElement as _, Styled as _, div, linear_color_stop,
    linear_gradient, px, rgb,
};
use rust_i18n::t;

use crate::device_previews::{
    imac_preview, laptop_preview, mac_mini_preview, terminal_preview, workstation_preview,
};
use crate::theme::ThemeColors;

/// Visual hardware illustration style for device cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceArt {
    MacBook,
    Workstation,
    Terminal,
    Desktop,
    CompactMini,
}

impl DeviceArt {
    /// Chooses a crisp device illustration deterministically from alias/peer label.
    #[must_use]
    pub fn from_label(label: &str) -> Self {
        let lower = label.to_ascii_lowercase();
        if lower.contains("macbook") || lower.contains("loopback") {
            Self::MacBook
        } else if lower.contains("win") || lower.contains("studio b") || lower.contains("pc") {
            Self::Workstation
        } else if lower.contains("ubuntu") || lower.contains("linux") || lower.contains("server") {
            Self::Terminal
        } else if lower.contains("imac") || lower.contains("design") {
            Self::Desktop
        } else if lower.contains("mini") || lower.contains("home") {
            Self::CompactMini
        } else {
            match label.bytes().fold(0u8, u8::wrapping_add) % 4 {
                0 => Self::MacBook,
                1 => Self::Workstation,
                2 => Self::Terminal,
                _ => Self::Desktop,
            }
        }
    }
}

/// Renders the blue gradient rounded-square `AirDesk` overlapping-screens logo.
#[must_use]
pub fn render_airdesk_logo(colors: ThemeColors) -> impl IntoElement {
    let grad = linear_gradient(
        135.0,
        linear_color_stop(rgb(0x0038_9BFF), 0.0),
        linear_color_stop(rgb(0x0000_62E6), 1.0),
    );
    div()
        .w(px(30.0))
        .h(px(30.0))
        .rounded(px(8.0))
        .bg(grad)
        .shadow_xs()
        .relative()
        .child(
            div()
                .absolute()
                .top(px(6.0))
                .left(px(5.0))
                .w(px(13.0))
                .h(px(10.0))
                .rounded(px(2.5))
                .border_1()
                .border_color(colors.accent_foreground),
        )
        .child(
            div()
                .absolute()
                .bottom(px(6.0))
                .right(px(5.0))
                .w(px(13.0))
                .h(px(10.0))
                .rounded(px(2.5))
                .bg(rgb(0x000A_7AFF))
                .border_1()
                .border_color(colors.accent_foreground),
        )
}

/// Renders a crisp layered GPUI hardware illustration for a peer card.
#[must_use]
pub fn render_device_art(art: DeviceArt, colors: ThemeColors) -> impl IntoElement {
    let body = match art {
        DeviceArt::MacBook => laptop_preview(),
        DeviceArt::Workstation => workstation_preview(),
        DeviceArt::Terminal => terminal_preview(),
        DeviceArt::Desktop => imac_preview(),
        DeviceArt::CompactMini => mac_mini_preview(colors),
    };

    div()
        .w_full()
        .h(px(102.0))
        .flex()
        .items_center()
        .justify_center()
        .child(body)
}

/// Renders `AirDesk` brand mark and version next to macOS traffic-light buttons.
pub(crate) fn render_brand_row(colors: ThemeColors) -> gpui::Div {
    let pad_left = if cfg!(target_os = "macos") {
        px(68.0)
    } else {
        px(4.0)
    };
    div()
        .pl(pad_left)
        .pt(px(2.0))
        .pb(px(6.0))
        .flex()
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
                        .child(t!("app.title").into_owned()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(colors.muted_foreground)
                        .child(t!("app.version").into_owned()),
                ),
        )
}
