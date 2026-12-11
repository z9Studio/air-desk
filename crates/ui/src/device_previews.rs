use gpui::{
    AnyElement, Background, IntoElement as _, ParentElement as _, Styled as _, div,
    linear_color_stop, linear_gradient, px, rgb,
};

use crate::theme::ThemeColors;

fn grad(deg: f32, top: u32, bottom: u32) -> Background {
    linear_gradient(
        deg,
        linear_color_stop(rgb(top), 0.0),
        linear_color_stop(rgb(bottom), 1.0),
    )
}

pub(crate) fn laptop_preview() -> AnyElement {
    let wall = grad(125.0, 0x00FB_923C, 0x001D_4ED8);
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .w(px(130.0))
                .h(px(80.0))
                .p(px(4.0))
                .rounded_t_lg()
                .bg(rgb(0x0011_1827))
                .child(
                    div()
                        .size_full()
                        .rounded(px(3.0))
                        .bg(wall)
                        .relative()
                        .child(
                            div()
                                .mx_auto()
                                .w(px(16.0))
                                .h(px(4.0))
                                .rounded_b_sm()
                                .bg(rgb(0x0011_1827)),
                        )
                        .child(
                            div()
                                .absolute()
                                .bottom(px(5.0))
                                .left(px(36.0))
                                .w(px(50.0))
                                .h(px(6.0))
                                .rounded_full()
                                .bg(rgb(0x00FF_FFFF))
                                .opacity(0.28),
                        ),
                ),
        )
        .child(
            div()
                .w(px(154.0))
                .h(px(6.0))
                .rounded_b_md()
                .bg(rgb(0x00CB_D5E1))
                .flex()
                .justify_center()
                .child(
                    div()
                        .w(px(24.0))
                        .h(px(2.5))
                        .rounded_b_sm()
                        .bg(rgb(0x0094_A3B8)),
                ),
        )
        .into_any_element()
}

pub(crate) fn workstation_preview() -> AnyElement {
    let win_bg = grad(145.0, 0x0093_C5FD, 0x001E_40AF);
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .w(px(130.0))
                .h(px(78.0))
                .p(px(4.0))
                .rounded_md()
                .bg(rgb(0x000F_172A))
                .child(
                    div()
                        .size_full()
                        .rounded(px(2.0))
                        .bg(win_bg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .w(px(46.0))
                                .h(px(42.0))
                                .rounded_full()
                                .bg(rgb(0x0025_63EB))
                                .opacity(0.75),
                        )
                        .child(
                            div()
                                .w(px(26.0))
                                .h(px(26.0))
                                .rounded_full()
                                .bg(rgb(0x0060_A5FA))
                                .opacity(0.8),
                        ),
                ),
        )
        .child(div().w(px(14.0)).h(px(11.0)).bg(rgb(0x0064_748B)))
        .child(
            div()
                .w(px(48.0))
                .h(px(3.5))
                .rounded_full()
                .bg(rgb(0x0094_A3B8)),
        )
        .into_any_element()
}

pub(crate) fn terminal_preview() -> AnyElement {
    let dot = |hex: u32| div().w(px(5.0)).h(px(5.0)).rounded_full().bg(rgb(hex));
    let bar = |w: f32, hex: u32| div().w(px(w)).h(px(3.5)).rounded_full().bg(rgb(hex));
    div()
        .w(px(130.0))
        .h(px(82.0))
        .rounded_md()
        .bg(rgb(0x002C_001E))
        .border_1()
        .border_color(rgb(0x0047_5569))
        .shadow_xs()
        .flex()
        .flex_col()
        .child(
            div()
                .px_2()
                .py_1()
                .bg(rgb(0x003D_1632))
                .flex()
                .gap_1()
                .child(dot(0x00EF_4444))
                .child(dot(0x00F5_9E0B))
                .child(dot(0x0022_C55E)),
        )
        .child(
            div()
                .p_2()
                .flex()
                .flex_col()
                .gap_1()
                .child(bar(48.0, 0x004A_DE80))
                .child(bar(82.0, 0x00CB_D5E1))
                .child(bar(64.0, 0x00F4_72B6)),
        )
        .into_any_element()
}

pub(crate) fn imac_preview() -> AnyElement {
    let wall = grad(135.0, 0x00FD_BA74, 0x00A7_8BFA);
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .w(px(126.0))
                .h(px(78.0))
                .rounded_md()
                .bg(rgb(0x00E2_E8F0))
                .border_1()
                .border_color(rgb(0x00CB_D5E1))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex_1()
                        .m(px(3.0))
                        .rounded(px(2.0))
                        .bg(wall)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .w(px(74.0))
                                .h(px(42.0))
                                .rounded_sm()
                                .bg(rgb(0x00FF_FFFF))
                                .shadow_xs(),
                        ),
                )
                .child(div().h(px(12.0)).bg(rgb(0x00E2_E8F0))),
        )
        .child(div().w(px(22.0)).h(px(12.0)).bg(rgb(0x00CB_D5E1)))
        .child(
            div()
                .w(px(50.0))
                .h(px(3.0))
                .rounded_full()
                .bg(rgb(0x0094_A3B8)),
        )
        .into_any_element()
}

pub(crate) fn mac_mini_preview(colors: ThemeColors) -> AnyElement {
    let body = grad(180.0, 0x00F1_F5F9, 0x00CB_D5E1);
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .w(px(110.0))
                .h(px(34.0))
                .rounded_lg()
                .bg(body)
                .border_1()
                .border_color(colors.border)
                .shadow_sm()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(12.0))
                        .h(px(12.0))
                        .rounded_full()
                        .bg(rgb(0x0033_4155)),
                ),
        )
        .child(
            div()
                .mt(px(2.0))
                .w(px(94.0))
                .h(px(3.0))
                .rounded_full()
                .bg(rgb(0x0033_4155))
                .opacity(0.25),
        )
        .into_any_element()
}
