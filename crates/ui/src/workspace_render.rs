use gpui::prelude::FluentBuilder as _;
use gpui::{
    Context, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use rust_i18n::t;

use crate::command_palette::render_command_palette;
use crate::panels::{
    render_active_session, render_address_book, render_connect_panel, render_lan_panel,
    render_settings, render_sidebar,
};
use crate::primitives::{ButtonVariant, button};
use crate::theme::{ThemeColors, theme};
use crate::workspace_view::{ActiveSection, WorkspaceView};

impl Render for WorkspaceView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let colors = theme(cx);
        let listen_port = self
            .host
            .as_ref()
            .map_or(self.config.listen_port, |h| h.local_addr().port());
        let sess_meta: Vec<(usize, String, bool)> = self
            .sessions
            .iter()
            .enumerate()
            .map(|(i, s)| {
                (
                    i,
                    s.read(cx).title.clone(),
                    self.section == ActiveSection::Session(i),
                )
            })
            .collect();

        let content = render_main_content(self, cx);
        let header = render_header(colors, cx);

        div()
            .id("workspace-root")
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .flex()
            .bg(colors.background)
            .text_color(colors.foreground)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let cmd_or_ctrl =
                    event.keystroke.modifiers.platform || event.keystroke.modifiers.control;
                if cmd_or_ctrl && event.keystroke.key == "k" {
                    this.palette_open = !this.palette_open;
                    cx.notify();
                } else if event.keystroke.key == "escape" && this.palette_open {
                    this.close_palette(cx);
                }
            }))
            .child(render_sidebar(
                self.identity.peer_id().as_str(),
                listen_port,
                self.section,
                &sess_meta,
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .p_4()
                    .gap_4()
                    .child(header)
                    .child(content),
            )
            .when(self.palette_open, |el| el.child(render_command_palette(cx)))
            .when_some(self.toast.as_ref(), |el, msg| {
                el.child(
                    div()
                        .absolute()
                        .bottom(px(16.0))
                        .right(px(16.0))
                        .px_4()
                        .py_2()
                        .rounded_md()
                        .bg(colors.danger)
                        .text_sm()
                        .text_color(colors.accent_foreground)
                        .child(msg.clone()),
                )
            })
    }
}

fn render_main_content(
    view: &WorkspaceView,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::AnyElement {
    match view.section {
        ActiveSection::Connect => render_connect_panel(
            &view.target_input,
            &view.password_input,
            &view.alias_input,
            view.identity.peer_id().as_str(),
            cx,
        )
        .into_any_element(),
        ActiveSection::Lan => render_lan_panel(&view.lan_peers, cx).into_any_element(),
        ActiveSection::AddressBook => render_address_book(
            view.peers.is_empty(),
            view.filtered_peers.len(),
            &view.search_input,
            cx,
        )
        .into_any_element(),
        ActiveSection::Settings => {
            render_settings(&view.config, &view.relay_input, cx).into_any_element()
        }
        ActiveSection::Session(idx) => view.sessions.get(idx).map_or_else(
            || div().into_any_element(),
            |s| render_active_session(s).into_any_element(),
        ),
    }
}

fn render_header(
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement + use<> {
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_sm()
                .text_color(colors.muted_foreground)
                .child(t!("app.subtitle").into_owned()),
        )
        .child(
            div()
                .flex()
                .gap_2()
                .child(
                    button(
                        "cmd-palette-btn",
                        t!("command.open_palette").into_owned(),
                        ButtonVariant::Ghost,
                        false,
                        colors,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.palette_open = true;
                        cx.notify();
                    })),
                )
                .child(
                    button(
                        "theme-toggle-btn",
                        t!("theme.toggle").into_owned(),
                        ButtonVariant::Ghost,
                        false,
                        colors,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_theme(cx))),
                ),
        )
}
