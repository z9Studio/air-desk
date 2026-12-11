use gpui::{
    Div, ElementId, FontWeight, Hsla, InteractiveElement as _, ParentElement as _, SharedString,
    Stateful, Styled as _, Svg, div, px, svg,
};

use crate::theme::ThemeColors;

/// Visual style variants for [`button`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Ghost,
    Secondary,
}

/// Renders a crisp embedded monochrome SVG icon tinted by `color`.
#[must_use]
pub fn icon_svg(path: &'static str, size_px: f32, color: Hsla) -> Svg {
    svg()
        .path(path)
        .size(px(size_px))
        .flex_shrink_0()
        .text_color(color)
}

/// Builds a styled clickable button element.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    selected: bool,
    colors: ThemeColors,
) -> Stateful<Div> {
    let (bg, fg) = match variant {
        ButtonVariant::Primary => (colors.accent, colors.accent_foreground),
        ButtonVariant::Secondary => (colors.surface, colors.foreground),
        ButtonVariant::Ghost if selected => (colors.surface_hover, colors.foreground),
        ButtonVariant::Ghost => (colors.background.opacity(0.0), colors.foreground),
    };

    let mut el = div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_lg()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .bg(bg)
        .text_color(fg);
    if variant == ButtonVariant::Secondary {
        el = el.border_1().border_color(colors.border).shadow_xs();
    }
    el.hover(move |s| {
        let hover_bg = match variant {
            ButtonVariant::Ghost | ButtonVariant::Secondary => colors.surface_hover,
            ButtonVariant::Primary => bg.opacity(0.9),
        };
        s.bg(hover_bg)
    })
    .child(label.into())
}

/// Builds a small square icon button (`Copy`, `Share`, `Bell`, etc.).
pub fn icon_button(
    id: impl Into<ElementId>,
    icon_path: &'static str,
    size_px: f32,
    tint: Hsla,
    colors: ThemeColors,
) -> Stateful<Div> {
    div()
        .id(id)
        .p_1p5()
        .rounded_md()
        .cursor_pointer()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .hover(move |s| s.bg(colors.surface_hover))
        .child(icon_svg(icon_path, size_px, tint))
}

/// Builds a left sidebar navigation item matching `AirDesk`'s active blue pill style.
pub fn nav_item(
    id: impl Into<ElementId>,
    icon_path: &'static str,
    label: impl Into<SharedString>,
    active: bool,
    colors: ThemeColors,
) -> Stateful<Div> {
    let fg = if active {
        colors.accent_foreground
    } else {
        colors.foreground
    };
    let icon_tint = if active {
        colors.accent_foreground
    } else {
        colors.muted_foreground
    };
    let mut row = div()
        .id(id)
        .flex()
        .items_center()
        .gap_2p5()
        .px_3()
        .py_2()
        .rounded_lg()
        .text_sm()
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .cursor_pointer()
        .text_color(fg)
        .child(icon_svg(icon_path, 15.0, icon_tint))
        .child(div().flex_1().min_w_0().child(label.into()));
    if active {
        row = row.bg(colors.accent).shadow_xs();
    } else {
        row = row.hover(move |s| s.bg(colors.surface_hover));
    }
    row
}

/// Builds a toggleable permission chip (`✓ Control`, `✓ Clipboard`, etc.).
pub fn perm_pill(
    id: impl Into<ElementId>,
    enabled: bool,
    label: impl Into<SharedString>,
    colors: ThemeColors,
) -> Stateful<Div> {
    let icon_color = if enabled {
        colors.accent
    } else {
        colors.muted_foreground
    };
    let text_color = if enabled {
        colors.foreground
    } else {
        colors.muted_foreground
    };
    div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap_1p5()
        .px_3()
        .py_1()
        .rounded_full()
        .border_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .shadow_xs()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(text_color)
        .cursor_pointer()
        .child(if enabled {
            icon_svg("icons/check.svg", 12.0, icon_color)
        } else {
            icon_svg("icons/lock.svg", 11.0, icon_color)
        })
        .child(label.into())
}

/// Builds a top header segmented tab item.
pub fn segmented_tab(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    colors: ThemeColors,
) -> Stateful<Div> {
    let mut el = div()
        .id(id)
        .px_4()
        .py_1()
        .rounded_md()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .child(label.into());
    if active {
        el = el
            .bg(colors.surface)
            .text_color(colors.foreground)
            .shadow_xs();
    } else {
        el = el.text_color(colors.muted_foreground);
    }
    el
}

/// Builds a selectable radio option row.
pub fn radio_option(
    id: impl Into<ElementId>,
    selected: bool,
    label: impl Into<SharedString>,
    colors: ThemeColors,
) -> Stateful<Div> {
    let ring_border = if selected {
        colors.accent
    } else {
        colors.border
    };

    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(if selected {
            colors.accent
        } else {
            colors.border
        })
        .bg(colors.surface)
        .cursor_pointer()
        .child(
            div()
                .w(px(14.0))
                .h(px(14.0))
                .rounded_full()
                .border_2()
                .border_color(ring_border)
                .flex()
                .items_center()
                .justify_center()
                .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(if selected {
                    colors.accent
                } else {
                    colors.surface
                })),
        )
        .child(
            div()
                .text_sm()
                .text_color(colors.foreground)
                .child(label.into()),
        )
}
