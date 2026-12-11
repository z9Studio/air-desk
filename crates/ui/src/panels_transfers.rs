use gpui::{
    Context, FontWeight, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px,
};
use rust_i18n::t;

use crate::primitives::{ButtonVariant, button};
use crate::session_types::TransferItem;
use crate::theme::theme;
use crate::workspace_view::WorkspaceView;

/// Renders Image 1's bottom `Active Transfers` card with progress bar and `Show in Finder`.
pub(crate) fn render_transfers_card(
    transfers: &[TransferItem],
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    let colors = theme(cx);
    let mut card = div()
        .p_4()
        .rounded_xl()
        .border_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .shadow_xs()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.foreground)
                .child(format!(
                    "{} ({})",
                    t!("files.active_transfers"),
                    transfers.len()
                )),
        );
    if transfers.is_empty() {
        return card.child(div().text_xs().text_color(colors.muted_foreground).child(
            "No active transfers. Select a file and click → or ←, or drop files onto AirDrop.",
        ));
    }
    for (idx, item) in transfers.iter().take(4).enumerate() {
        let dot_color = if item.completed {
            colors.success
        } else {
            colors.accent
        };
        let path_opt = item.local_path.clone();
        let mut row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .py_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().w(px(7.0)).h(px(7.0)).rounded_full().bg(dot_color))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.foreground)
                            .child(format!("{} • {}", item.file_name, item.status)),
                    ),
            );
        if !item.completed {
            row = row.child(
                div()
                    .w(px(180.0))
                    .h(px(4.0))
                    .rounded_full()
                    .bg(colors.muted_surface)
                    .child(
                        div()
                            .w(px(110.0))
                            .h(px(4.0))
                            .rounded_full()
                            .bg(colors.accent),
                    ),
            );
        } else if let Some(path) = path_opt {
            row = row.child(
                button(
                    ("tf-show", idx),
                    t!("files.show_finder").into_owned(),
                    ButtonVariant::Ghost,
                    false,
                    colors,
                )
                .on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&path))),
            );
        }
        card = card.child(row);
    }
    card
}
