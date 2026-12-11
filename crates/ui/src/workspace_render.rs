use gpui::prelude::FluentBuilder as _;
use gpui::{
    Context, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, px,
};

use crate::command_palette::render_command_palette;
use crate::panels::{
    active_status_pill, render_active_session, render_address_book, render_devices_panel,
    render_header, render_lan_panel, render_security_panel, render_settings,
    render_shared_files_panel, render_sidebar,
};
use crate::theme::theme;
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

        let status_text = active_status_pill(self, listen_port, cx);
        let content = render_main_content(self, cx);
        let header = render_header(
            &self.config.device_name,
            self.section,
            &status_text,
            colors,
            cx,
        );
        let drop_imgs = std::mem::take(&mut self.pending_drop_images);

        div()
            .id("workspace-root")
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .flex()
            .bg(colors.background)
            .text_color(colors.foreground)
            .when(!drop_imgs.is_empty(), |el| {
                el.child(
                    canvas(
                        |_, _, _| {},
                        move |_bounds, (), window, _| {
                            for img in drop_imgs {
                                let _ = window.drop_image(img);
                            }
                        },
                    )
                    .w_0()
                    .h_0(),
                )
            })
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
                &self.config.device_name,
                self.identity.peer_id().as_str(),
                self.host_pin.as_deref(),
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
                    .child(header)
                    .child(
                        div()
                            .id("main-scroll")
                            .flex_1()
                            .min_h_0()
                            .p_5()
                            .when(!matches!(self.section, ActiveSection::Session(_)), |el| {
                                el.overflow_y_scroll()
                            })
                            .child(content),
                    ),
            )
            .when(self.palette_open, |el| el.child(render_command_palette(cx)))
            .when_some(self.toast.as_ref(), |el, msg| {
                el.child(render_toast(msg, colors))
            })
    }
}

fn render_toast(msg: &str, colors: crate::theme::ThemeColors) -> gpui::Div {
    div()
        .absolute()
        .bottom(px(16.0))
        .right(px(16.0))
        .px_4()
        .py_2()
        .rounded_lg()
        .bg(colors.foreground)
        .text_xs()
        .text_color(colors.surface)
        .child(msg.to_owned())
}

fn render_main_content(
    view: &WorkspaceView,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::AnyElement {
    match view.section {
        ActiveSection::Connect => render_devices_panel(
            &view.config,
            &view.target_input,
            &view.password_input,
            &view.alias_input,
            view.show_connect_options,
            &view.lan_peers,
            &view.peers,
            cx,
        )
        .into_any_element(),
        ActiveSection::Favorites => render_address_book(
            view.peers.is_empty(),
            view.favorite_peers().len(),
            true,
            &view.search_input,
            cx,
        )
        .into_any_element(),
        ActiveSection::AddressBook => render_address_book(
            view.peers.is_empty(),
            view.filtered_peers.len(),
            false,
            &view.search_input,
            cx,
        )
        .into_any_element(),
        ActiveSection::SharedFiles => {
            render_shared_files_panel(&view.local_files, cx).into_any_element()
        }
        ActiveSection::Lan => render_lan_panel(&view.lan_peers, cx).into_any_element(),
        ActiveSection::Security => {
            render_security_panel(&view.config, &view.settings_password_input, cx)
                .into_any_element()
        }
        ActiveSection::Settings => render_settings(
            &view.config,
            &view.relay_input,
            &view.settings_password_input,
            cx,
        )
        .into_any_element(),
        ActiveSection::Session(idx) => view.sessions.get(idx).map_or_else(
            || div().into_any_element(),
            |s| render_active_session(s).into_any_element(),
        ),
    }
}
