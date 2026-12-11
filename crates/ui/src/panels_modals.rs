use gpui::{
    Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use rust_i18n::t;
use vexel_core::{NewPeer, send_wake_on_lan};

use crate::primitives::{ButtonVariant, button};
use crate::theme::{ThemeColors, theme};
use crate::workspace_view::WorkspaceView;

/// Strips `airdesk.link/` or `airdesk://` prefixes from user-entered peer IDs.
#[must_use]
pub(crate) fn strip_airdesk_link(raw: &str) -> String {
    let trimmed = raw.trim();
    for prefix in [
        "https://airdesk.link/",
        "http://airdesk.link/",
        "airdesk.link/",
        "airdesk://",
    ] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return rest.trim_matches('/').to_owned();
        }
    }
    trimmed.to_owned()
}

impl WorkspaceView {
    pub fn toggle_add_modal(&mut self, cx: &mut Context<'_, Self>) {
        self.add_modal_open = !self.add_modal_open;
        cx.notify();
    }

    pub fn submit_add_computer(&mut self, cx: &mut Context<'_, Self>) {
        let raw_id = self.add_inputs.peer_id.read(cx).value().trim().to_owned();
        let alias = self.add_inputs.alias.read(cx).value().trim().to_owned();
        let ep = self.add_inputs.endpoint.read(cx).value().trim().to_owned();
        let mac = self.add_inputs.mac_addr.read(cx).value().trim().to_owned();
        let normalized_id = strip_airdesk_link(&raw_id);
        let peer = match NewPeer::try_new(normalized_id, alias, ep).and_then(|p| p.with_mac(&mac)) {
            Ok(p) => p,
            Err(err) => {
                self.show_toast(err.to_string(), cx);
                return;
            }
        };
        let db = self.db.clone();
        self.spawn_db_task(
            cx,
            move || db.upsert_peer(&peer),
            |view, saved, cx| {
                if let Some(existing) = view.peers.iter_mut().find(|p| p.peer_id == saved.peer_id) {
                    *existing = saved;
                } else {
                    view.peers.insert(0, saved);
                }
                view.recompute_filter();
                view.add_modal_open = false;
                view.show_toast("Computer saved".to_owned(), cx);
            },
        );
    }

    pub fn wake_peer(&mut self, mac: &str, endpoint: &str, cx: &mut Context<'_, Self>) {
        let mac_str = mac.to_owned();
        let ip_opt = endpoint
            .split(':')
            .next()
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        self.spawn_db_task(
            cx,
            move || send_wake_on_lan(&mac_str, ip_opt.as_deref()).map(|()| mac_str),
            |view, mac_sent, cx| {
                view.show_toast(format!("Sent Wake-on-LAN packet to {mac_sent}"), cx);
            },
        );
    }
}

/// Renders the `+ Add Computer` modal overlay for adding a Peer ID + direct IP + Wake-on-LAN MAC.
pub(crate) fn render_add_computer_modal(
    own_peer_id: &str,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Stateful<gpui::Div> {
    let colors = theme(cx);
    let view = cx.entity().read(cx);
    let share_url = format!("airdesk.link/{}", own_peer_id.to_lowercase());
    let (id_in, al_in, ep_in, mac_in) = (
        view.add_inputs.peer_id.clone(),
        view.add_inputs.alias.clone(),
        view.add_inputs.endpoint.clone(),
        view.add_inputs.mac_addr.clone(),
    );

    let card = div()
        .w(px(460.0))
        .p_5()
        .rounded_2xl()
        .border_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .shadow_lg()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors.foreground)
                        .child(t!("connect.add_modal_title").into_owned()),
                )
                .child(
                    button("add-modal-x", "✕", ButtonVariant::Ghost, false, colors)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_add_modal(cx))),
                ),
        )
        .child(
            div()
                .px_3()
                .py_2()
                .rounded_lg()
                .bg(colors.muted_surface)
                .text_xs()
                .text_color(colors.muted_foreground)
                .child(format!("This computer link: {share_url} ({own_peer_id})")),
        )
        .child(id_in)
        .child(al_in)
        .child(ep_in)
        .child(mac_in)
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(
                    button(
                        "add-modal-cancel",
                        "Cancel",
                        ButtonVariant::Ghost,
                        false,
                        colors,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_add_modal(cx))),
                )
                .child(
                    button(
                        "add-modal-save",
                        t!("connect.save_peer_btn").into_owned(),
                        ButtonVariant::Primary,
                        false,
                        colors,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.submit_add_computer(cx))),
                ),
        );

    div()
        .id("add-modal-backdrop")
        .occlude()
        .absolute()
        .inset_0()
        .bg(colors.foreground.opacity(0.35))
        .flex()
        .items_center()
        .justify_center()
        .on_click(cx.listener(|this, _, _, cx| this.toggle_add_modal(cx)))
        .child(card.occlude())
}

pub(crate) fn render_add_card(
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement + use<> {
    let muted = |text: String| {
        div()
            .text_xs()
            .text_color(colors.muted_foreground)
            .child(text)
    };
    div()
        .id("card-add-computer")
        .p_4()
        .min_h(px(210.0))
        .rounded(px(14.0))
        .border_1()
        .border_dashed()
        .border_color(colors.border)
        .bg(colors.surface.opacity(0.6))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1p5()
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| this.toggle_add_modal(cx)))
        .child(
            div()
                .text_2xl()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.accent)
                .child("+"),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.foreground)
                .child(t!("connect.add_computer").into_owned()),
        )
        .child(muted(t!("connect.add_subtitle").into_owned()))
        .child(muted(t!("connect.add_platforms").into_owned()))
}
